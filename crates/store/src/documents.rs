//! Local, text-only readers for the desktop preview and the agent attachment.
use std::path::Path;

#[cfg(target_os="macos")]
#[link(name="PDFKit",kind="framework")]
unsafe extern "C" {}

#[cfg(target_os="macos")]
fn pdf(path:&Path)->Option<String>{
    use objc2::{class,msg_send_id,rc::{autoreleasepool,Retained},runtime::AnyObject};
    use objc2_foundation::{NSString,NSURL};
    // SAFETY: PDFDocument.initWithURL: accepts a file NSURL. The nullable
    // string accessor returns an NSString. Retained values stay on this thread.
    autoreleasepool(|_| unsafe {
        let url=NSURL::fileURLWithPath(&NSString::from_str(path.to_str()?));
        let doc:Option<Retained<AnyObject>>=msg_send_id![msg_send_id![class!(PDFDocument),alloc],initWithURL:&*url];
        let doc=doc?;
        let text:Option<Retained<NSString>>=msg_send_id![&*doc,string];
        text.map(|t|t.to_string())
    })
}

#[cfg(target_os="macos")]
pub fn local(path:&Path)->Option<(String,&'static str)>{
    let path=path.canonicalize().ok()?;
    let ext=path.extension()?.to_str()?.to_lowercase();
    let (text,how)=match ext.as_str(){
        "pdf"=>(pdf(&path)?,"PDF text"),
        "docx"|"doc"|"rtf"|"odt"=>{
            let out=std::process::Command::new("/usr/bin/textutil")
                .args(["-convert","txt","-stdout","-encoding","UTF-8","-noload"]).arg(path)
                .stdin(std::process::Stdio::null()).output().ok()?;
            if !out.status.success(){return None}
            (String::from_utf8(out.stdout).ok()?,"document text")
        }
        _=>return None
    };
    (!text.trim().is_empty()).then_some((text,how))
}
#[cfg(not(target_os="macos"))]
pub fn local(_: &Path)->Option<(String,&'static str)>{None}
