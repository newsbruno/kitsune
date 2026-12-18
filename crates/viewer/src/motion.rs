use super::*;
use vello::kurbo::Vec2;

impl Cursor {
    pub fn new(p:Presence)->Self{
        Self{focus:None,section:String::new(),at:Point::new(p.x,p.y),velocity:Vec2::ZERO,trail:Default::default(),presence:p}
    }
    pub fn reset(&mut self){
        self.velocity=Vec2::ZERO;
        self.trail.clear();
        self.at=Point::new(self.presence.x,self.presence.y);
    }
    // Exact solution of a critically damped spring. A new target preserves
    // velocity. A suspended window must not replay stale mouse movements.
    pub fn step(&mut self,target:Point,dt:f64,now:Instant,reduced:bool)->bool{
        let delta=self.at-target;
        if reduced || dt>0.15 || !delta.hypot().is_finite(){
            self.reset();
            self.at=target;
            return false
        }
        let moving=delta.hypot()>0.25 || self.velocity.hypot()>3.;
        if moving {
            let rate=22.;
            let decay=(-rate*dt).exp();
            let drift=self.velocity+delta*rate;
            self.at=target+(delta+drift*dt)*decay;
            self.velocity=(self.velocity-drift*(rate*dt))*decay;
            if self.trail.back().is_none_or(|(p,t)|now.duration_since(*t).as_millis()>=8 && (*p-self.at).hypot()>0.45){
                self.trail.push_back((self.at,now));
            }
        }else{self.at=target;self.velocity=Vec2::ZERO;}
        while self.trail.front().is_some_and(|(_,t)|now.duration_since(*t).as_millis()>240){
            self.trail.pop_front();
        }
        moving || !self.trail.is_empty()
    }
}

#[test]
fn cursor_tracks_elapsed_time_and_settles(){
    fn simulate(fps:u32)->Cursor{
        let mut c=Cursor::new(Presence{author:"A".into(),space:"test".into(),x:0.,y:0.,intent:String::new(),age_seconds:0.});
        let start=Instant::now();
        for i in 1..=fps/5 {
            c.step(Point::new(400.,100.),1./fps as f64,start+Duration::from_secs_f64(i as f64/fps as f64),false);
            assert!(c.at.x<=400.);
        }
        c
    }
    let mut c=simulate(60);
    assert!((c.at-simulate(120).at).hypot()<0.01);
    assert!(!c.step(Point::new(0.,20.),0.01,Instant::now(),true));
    assert!(c.trail.is_empty());
}
