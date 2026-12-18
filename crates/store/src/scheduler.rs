//! Shared admission for expensive work. Only leaf jobs acquire tickets. A
//! coordinator waiting for its children must never occupy the last slot.
use std::fs::{self,File,OpenOptions,TryLockError};
use std::io;
use std::os::unix::fs::{DirBuilderExt,MetadataExt,OpenOptionsExt};
use std::path::{Path,PathBuf};
use std::process::{Child,Command,ExitStatus};
use std::sync::{Mutex,OnceLock};
use std::time::{Duration,Instant,SystemTime,UNIX_EPOCH};
use serde_json::{Value,json};

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Kind { Preview, Interactive, Build, Worker, Sync }

impl Kind {
    fn priority(self)->u64 {
        match self {
            Self::Preview|Self::Interactive=>0, Self::Build=>1,
            Self::Worker=>2, Self::Sync=>3,
        }
    }

    // Admission estimates, not enforced limits on a subprocess's allocation.
    fn mib(self)->u64 {
        match self {Self::Preview=>256, Self::Sync=>384, _=>768}
    }
}

fn root()->io::Result<PathBuf>{
    // /tmp is shared across GUI and shell sessions with different TMPDIRs.
    let uid=unsafe { libc::geteuid() };
    let path=PathBuf::from(format!("/tmp/kitsune-queue-v1-{uid}"));
    match fs::DirBuilder::new().mode(0o700).create(&path){
        Ok(())=>{},
        Err(e) if e.kind()==io::ErrorKind::AlreadyExists=>{},
        Err(e)=>return Err(e),
    }
    let m=path.symlink_metadata()?;
    if !m.is_dir() || m.uid()!=uid || m.mode()&0o077!=0{
        return Err(io::Error::other("The scheduler needs a private directory"));
    }
    Ok(path)
}

/// How many agents may run at once. A builder mostly waits for its model, so four cost this machine little;
/// `policy` still drops to one, or none, when memory, processor or storage run short.
pub fn ceiling()->usize {
    let cpus=std::thread::available_parallelism().map_or(1,usize::from);
    let requested=std::env::var("KITSUNE_PARALLELISM").ok()
        .and_then(|s|s.parse::<usize>().ok()).unwrap_or(4);
    requested.clamp(1,4).min(cpus.saturating_sub(1).max(1))
}

#[derive(Clone,Copy,Debug,Default)]
struct Sample {
    cpu:Option<u64>,
    available:Option<u64>,
    pressure:i32,
    free_disk:Option<u64>,
}

#[cfg(target_os="macos")]
fn system(s:&mut Sample){
    use libc::*;
    // Keep one host send right. The Mach counters are cumulative across CPUs.
    static HOST:OnceLock<mach_port_t>=OnceLock::new();
    static LAST:Mutex<Option<[u32;4]>>=Mutex::new(None);
    // SAFETY: all buffers match the documented Mach flavors and word counts.
    unsafe {
        #[allow(deprecated)]
        let host=*HOST.get_or_init(||mach_host_self());
        let mut info:host_cpu_load_info=std::mem::zeroed();
        let mut n=HOST_CPU_LOAD_INFO_COUNT;
        if host_statistics(host,HOST_CPU_LOAD_INFO,(&mut info as *mut host_cpu_load_info).cast(),&mut n)==0 {
            let ticks=info.cpu_ticks;
            if let Some(old)=LAST.lock().unwrap_or_else(|e|e.into_inner()).replace(ticks){
                let delta=|i:usize| ticks[i].wrapping_sub(old[i]) as u64;
                let total=(0..4).map(delta).sum::<u64>();
                if total>0 {s.cpu=Some(100-100*delta(CPU_STATE_IDLE as usize)/total);}
            }
        }
        let mut vm:vm_statistics64=std::mem::zeroed();
        let mut count=HOST_VM_INFO64_COUNT;
        let page=sysconf(_SC_PAGESIZE);
        if page>0 && host_statistics64(host,HOST_VM_INFO64,(&mut vm as *mut vm_statistics64).cast(),&mut count)==0 {
            s.available=Some((vm.free_count as u64+vm.inactive_count as u64)*page as u64/1048576);
        }
        let mut size=std::mem::size_of::<i32>();
        sysctlbyname(c"kern.memorystatus_vm_pressure_level".as_ptr(),(&mut s.pressure as *mut i32).cast(),
                     &mut size,std::ptr::null_mut(),0);
    }
}
#[cfg(not(target_os="macos"))]
fn system(s:&mut Sample){
    if let Ok(mem)=fs::read_to_string("/proc/meminfo"){
        s.available=mem.lines().find(|l|l.starts_with("MemAvailable:"))
            .and_then(|l|l.split_whitespace().nth(1)?.parse::<u64>().ok()).map(|k|k/1024);
    }
    let mut load=0.;
    if unsafe{libc::getloadavg(&mut load,1)}==1{
        s.cpu=Some((load*100./std::thread::available_parallelism().map_or(1,usize::from) as f64).min(100.) as u64);
    }
}

// A first observation needs two CPU tick counts. The CLI can wait briefly,
// while the desktop just displays a placeholder until its next update.
pub fn measured_status()->io::Result<Value>{
    if sample().cpu.is_none(){
        std::thread::sleep(Duration::from_millis(100));
        let mut s=Sample::default();
        system(&mut s);
        let mut result=status()?;
        result["cpu_percent"]=json!(s.cpu);
        if s.cpu.is_some_and(|n|n>=85) && result["limit"].as_u64().unwrap_or(0)>1 {
            result["limit"]=json!(1);
            result["reason"]=json!("High CPU use");
        }
        return Ok(result)
    }
    status()
}

fn sample()->Sample {
    static CACHE:Mutex<Option<(Instant,Sample)>>=Mutex::new(None);
    let mut cache=CACHE.lock().unwrap_or_else(|e|e.into_inner());
    if let Some((time,s))=*cache {
        if time.elapsed()<Duration::from_millis(750){return s}
    }
    let mut s=Sample::default();
    system(&mut s);
    // SAFETY: statvfs writes to a properly aligned output buffer on success.
    unsafe {
        let mut v:libc::statvfs=std::mem::zeroed();
        if libc::statvfs(c"/tmp".as_ptr(),&mut v)==0{
            s.free_disk=Some(v.f_bavail as u64*v.f_frsize as u64/1048576);
        }
    }
    *cache=Some((Instant::now(),s));
    s
}

impl Sample {
    fn policy(self,cap:usize)->(usize,&'static str){
        if self.free_disk.is_some_and(|n|n<512){return (0,"Storage critically low")}
        if self.pressure>=4 || self.available.is_some_and(|n|n<512){return (0,"Memory critically low")}
        if self.pressure>=2 || self.available.is_some_and(|n|n<2304){return (1,"Saving memory")}
        if self.cpu.is_some_and(|n|n>=85){return (1,"High CPU use")}
        if self.free_disk.is_some_and(|n|n<4096){return (1,"Saving storage")}
        if self.available.is_none(){return (1,"Memory reading unavailable")}
        (cap,"Normal")
    }
}

fn now()->u64{
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_micros() as u64
}

#[derive(Debug)]
struct Entry {
    name:String, running:bool, priority:u64, mib:u64, cap:usize, stamp:u64, owner:u32,
}
impl Entry {
    fn parse(name:&str)->Option<Self>{
        let mut x=name.split('-');
        let running=match x.next()?{"run"=>true,"wait"=>false,_=>return None};
        Some(Self{running,stamp:x.next()?.parse().ok()?,owner:x.next()?.parse().ok()?,
            priority:x.next()?.parse().ok()?,mib:x.next()?.parse().ok()?,
            cap:x.next()?.parse().ok()?,name:name.into()})
    }

    fn order(&self,at:u64)->(u64,u64,&str){
        // After 45s even a sync job competes at interactive priority.
        let rank=self.priority.saturating_sub(at.saturating_sub(self.stamp)/15_000_000);
        (rank,self.stamp,&self.name)
    }
}

fn lock(f:&File)->io::Result<bool>{
    match f.try_lock(){
        Ok(())=>Ok(true),Err(TryLockError::WouldBlock)=>Ok(false),
        Err(TryLockError::Error(e))=>Err(e)
    }
}

fn gate(dir:&Path)->io::Result<File>{
    OpenOptions::new().read(true).write(true).create(true).truncate(false)
        .mode(0o600).custom_flags(libc::O_NOFOLLOW).open(dir.join("gate"))
}

struct Queue {
    entries:Vec<Entry>, limit:usize, reason:&'static str, reserved:u64, active:usize, sample:Sample
}

impl Queue {
    // Call under the gate. The OS releases ticket locks on exit, including SIGKILL.
    fn read(dir:&Path,sample:Sample,cap:usize)->io::Result<Self>{
        let mut entries=vec![];
        let mut max=cap;
        for item in fs::read_dir(dir)? {
            let item=item?;
            let Some(entry)=Entry::parse(&item.file_name().to_string_lossy()) else{continue};
            let f=match OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW).open(item.path()){
                Ok(f)=>f,Err(e) if e.kind()==io::ErrorKind::NotFound=>continue,Err(e)=>return Err(e),
            };
            if lock(&f)? {
                let _=fs::remove_file(item.path());
                continue;
            }
            max=max.min(entry.cap);
            entries.push(entry);
        }
        let (limit,reason)=sample.policy(max);
        let active=entries.iter().filter(|e|e.running).count();
        let reserved=entries.iter().filter(|e|e.running).map(|e|e.mib).sum();
        Ok(Self{entries,limit,reason,reserved,active,sample})
    }

    fn next(&self)->Option<&str>{
        if self.active>=self.limit {return None}
        let at=now();
        self.entries.iter().filter(|e|!e.running && (self.active==0 ||
            self.sample.available.is_none_or(|m|self.reserved+e.mib+1024<=m)))
            .min_by_key(|e|e.order(at)).map(|e|e.name.as_str())
    }
}

pub fn status()->io::Result<Value>{
    let dir=root()?;
    let guard=gate(&dir)?;
    if !lock(&guard)? {return Err(io::ErrorKind::WouldBlock.into())}
    let q=Queue::read(&dir,sample(),ceiling())?;
    Ok(json!({"active":q.active,"queued":q.entries.len()-q.active,"limit":q.limit,
        "reason":q.reason,"cpu_percent":q.sample.cpu,"estimated_available_mib":q.sample.available,
        "reserved_mib":q.reserved,"free_disk_mib":q.sample.free_disk,
        "waiting":q.entries.iter().filter(|e|!e.running).map(|e|e.owner).collect::<Vec<_>>()}))
}

pub struct Ticket {
    path:PathBuf, _lease:File, admitted:bool, since:Instant, retry:Option<Instant>,
}

impl Ticket {
    pub fn new(kind:Kind)->io::Result<Self>{
        Self::in_dir(&root()?,kind,ceiling())
    }

    fn in_dir(dir:&Path,kind:Kind,cap:usize)->io::Result<Self>{
        static SERIAL:std::sync::atomic::AtomicU64=std::sync::atomic::AtomicU64::new(0);
        let id=SERIAL.fetch_add(1,std::sync::atomic::Ordering::Relaxed);
        let name=format!("wait-{}-{}-{}-{}-{cap}-{id}",now(),std::process::id(),kind.priority(),kind.mib());
        let path=dir.join(name);
        let gate=gate(dir)?;
        gate.lock()?;
        let lease=File::options().create_new(true).write(true).mode(0o600).open(&path)?;
        lease.lock()?;
        Ok(Self{path,_lease:lease,admitted:false,since:Instant::now(),retry:None})
    }

    pub fn poll(&mut self)->io::Result<bool>{
        if self.admitted{return Ok(true)}
        if self.since.elapsed()>Duration::from_secs(180){
            return Err(io::Error::new(io::ErrorKind::TimedOut,"Kitsune is busy or short of resources. Try again later."));
        }
        if self.retry.is_some_and(|t|t.elapsed()<Duration::from_millis(100)){return Ok(false)}
        self.retry=Some(Instant::now());
        self.admit(sample(),ceiling())
    }

    fn admit(&mut self,s:Sample,cap:usize)->io::Result<bool>{
        let dir=self.path.parent().unwrap();
        let guard=gate(dir)?;
        if !lock(&guard)? {return Ok(false)}
        let q=Queue::read(dir,s,cap)?;
        let name=self.path.file_name().unwrap().to_str().unwrap();
        if q.next()!=Some(name){return Ok(false)}
        let path=dir.join(name.replacen("wait","run",1));
        fs::rename(&self.path,&path)?;
        self.path=path;
        self.admitted=true;
        Ok(true)
    }

    pub fn acquire(kind:Kind,cancel:impl Fn()->bool)->io::Result<Self>{
        let mut t=Self::new(kind)?;
        loop {
            if cancel(){return Err(io::ErrorKind::Interrupted.into())}
            if t.poll()?{return Ok(t)}
            std::thread::sleep(Duration::from_millis(180));
        }
    }
}

impl Drop for Ticket {
    fn drop(&mut self){let _=fs::remove_file(&self.path);}
}

// Polling a queued job never waits for a slot. Siblings already running can
// finish, stream output, observe Stop and release their own permits.
static AGENTS:Mutex<Vec<i32>>=Mutex::new(Vec::new());

pub(crate) fn stop_agents(){
    let groups=AGENTS.lock().unwrap_or_else(|e|e.into_inner());
    for pid in groups.iter(){
        unsafe {libc::kill(-*pid,libc::SIGKILL);}
    }
}

pub struct Agent {
    pending:Option<Command>,
    child:Option<Child>,
    ticket:Option<Ticket>,
    started:Option<Instant>,
    status:Option<ExitStatus>,
}

impl Agent {
    pub fn spawn(cmd:Command,kind:Kind)->io::Result<Self>{
        let mut job=Self{pending:Some(cmd),child:None,ticket:Some(Ticket::new(kind)?),started:None,status:None};
        job.launch()?;
        Ok(job)
    }

    fn launch(&mut self)->io::Result<()> {
        if self.pending.is_some() && self.ticket.as_mut().unwrap().poll()?{
            let mut cmd=self.pending.take().unwrap();
            use std::os::unix::process::CommandExt;
            let mut groups=AGENTS.lock().unwrap_or_else(|e|e.into_inner());
            let child=cmd.process_group(0).spawn()?;
            groups.push(child.id() as i32);
            self.child=Some(child);
            self.started=Some(Instant::now());
        }
        Ok(())
    }

    pub fn elapsed(&self)->Duration {self.started.map_or(Duration::ZERO,|t|t.elapsed())}

    pub fn try_wait(&mut self)->io::Result<Option<ExitStatus>>{
        if self.status.is_some(){return Ok(self.status)}
        self.launch()?;
        if self.pending.is_some(){return Ok(None)}
        let child=self.child.as_mut().ok_or_else(||io::Error::other("Agent unavailable"))?;
        let mut groups=AGENTS.lock().unwrap_or_else(|e|e.into_inner());
        if let Some(exit)=child.try_wait()?{
            groups.retain(|pid|*pid!=child.id() as i32);
            self.status=Some(exit);
            self.child=None;
            self.ticket=None;
        }
        Ok(self.status)
    }

    pub fn stop(&mut self){
        self.pending=None;
        if let Some(mut child)=self.child.take(){
            let mut groups=AGENTS.lock().unwrap_or_else(|e|e.into_inner());
            groups.retain(|pid|*pid!=child.id() as i32);
            super::extra::stop(&mut child);
        }
        self.ticket=None;
    }
}

impl Drop for Agent {
    fn drop(&mut self){self.stop()}
}

#[cfg(test)]
mod tests {
    use super::*;

    fn normal()->Sample {
        Sample{cpu:Some(10),available:Some(6000),free_disk:Some(10000),pressure:1}
    }

    #[test]
    fn pressure_reduces_concurrency_without_preempting(){
        let mut s=normal();
        assert_eq!(s.policy(2).0,2);
        s.cpu=Some(90);
        assert_eq!(s.policy(2).0,1);
        s=normal();
        s.available=Some(1800);
        assert_eq!(s.policy(2).0,1);
        s.pressure=4;
        assert_eq!(s.policy(2).0,0);
        s=normal();
        s.free_disk=Some(100);
        assert_eq!(s.policy(2).0,0);
    }

    #[test]
    fn lock_recovery_priority_cancel_and_resume(){
        let dir=std::env::temp_dir().join(format!("queue-test-{}-{}",std::process::id(),now()));
        fs::create_dir(&dir).unwrap();
        let ticket=|kind|Ticket::in_dir(&dir,kind,2).unwrap();
        let old=Entry::parse("wait-1-9999-3-384-2-0").unwrap();
        assert_eq!(old.order(45_000_001).0,0);
        let mut first=ticket(Kind::Build);
        let mut second=ticket(Kind::Worker);
        let mut idle=ticket(Kind::Sync);
        assert!(first.admit(normal(),2).unwrap());
        assert!(second.admit(normal(),2).unwrap());
        assert!(!idle.admit(normal(),2).unwrap());
        let mut interactive=ticket(Kind::Interactive);
        drop(second);
        assert!(!idle.admit(normal(),2).unwrap());
        let mut high=normal();
        high.cpu=Some(92);
        assert!(!interactive.admit(high,2).unwrap());
        assert!(interactive.admit(normal(),2).unwrap());
        drop(interactive);
        drop(first);
        let pending=ticket(Kind::Preview);
        drop(pending);
        fs::write(dir.join("run-1-9999-0-768-1-0"),"").unwrap();
        assert!(idle.admit(normal(),2).unwrap());
        drop(idle);
        assert_eq!(fs::read_dir(&dir).unwrap().count(),1);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn system_budget_is_available(){
        let s=sample();
        eprintln!("scheduler sample {s:?}");
        assert!(s.free_disk.is_some());
        #[cfg(target_os="macos")]
        assert!(s.available.is_some());
    }
}

// Give the CLI guard time to stop agent process groups. Never join on the UI thread.
pub fn cancel_request(mut child:Child){
    if !matches!(child.try_wait(),Ok(None)){return}
    unsafe {libc::kill(child.id() as i32,libc::SIGTERM);}
    std::thread::spawn(move||{
        for _ in 0..30{
            if !matches!(child.try_wait(),Ok(None)){return}
            std::thread::sleep(Duration::from_millis(50));
        }
        let _=child.kill();
        let _=child.wait();
    });
}
