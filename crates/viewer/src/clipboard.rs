// Winit dispatches input on the main thread, within an AppKit autorelease pool.
#[cfg(all(target_os="macos",not(test)))]
mod platform {
    use objc2_app_kit::{NSPasteboard,NSPasteboardTypeString};
    use objc2_foundation::NSString;

    pub fn read()->String {
        // SAFETY: The system pasteboard type is an NSString constant. Copy
        // the result to Rust before returning to the event loop.
        unsafe {
            NSPasteboard::generalPasteboard().stringForType(NSPasteboardTypeString)
                .map(|s|s.to_string()).unwrap_or_default()
        }
    }
    pub fn write(text:&str)->bool {
        let string=NSString::from_str(text);
        // SAFETY: The string and pasteboard stay retained throughout the write.
        unsafe {
            let board=NSPasteboard::generalPasteboard();
            board.clearContents();
            board.setString_forType(&string,NSPasteboardTypeString)
        }
    }
}

#[cfg(all(not(target_os="macos"),not(test)))]
mod platform {
    use std::process::{Command,Stdio};
    use std::io::Write;
    pub fn write(text:&str)->bool{
        let tools: &[(&str, &[&str])] = if cfg!(windows) { &[("clip", &[])] } else { &[("wl-copy", &[]), ("xclip", &["-selection", "clipboard"])] };
        for (tool,args) in tools {
            if let Ok(mut child)=Command::new(tool).args(*args).stdin(Stdio::piped()).spawn(){
                let ok=child.stdin.take().is_some_and(|mut input|input.write_all(text.as_bytes()).is_ok());
                if child.wait().is_ok_and(|s|s.success()) && ok{return true}
            }
        }
        false
    }
    pub fn read()->String {
        let tools: &[(&str, &[&str])] = if cfg!(windows) { &[("powershell", &["-NoProfile", "-Command", "Get-Clipboard -Raw"])] } else { &[("wl-paste", &["--no-newline"]), ("xclip", &["-selection", "clipboard", "-o"])] };
        for (tool,args) in tools {
            if let Ok(out)=Command::new(tool).args(*args).output(){
                if out.status.success(){return String::from_utf8_lossy(&out.stdout).into_owned()}
            }
        }
        String::new()
    }
}

// Tests must never read or overwrite the user's clipboard.
#[cfg(test)]
mod platform {
    use std::cell::RefCell;
    thread_local!{static BOARD:RefCell<String>=const{RefCell::new(String::new())};}
    pub fn read()->String{BOARD.with(|b|b.borrow().clone())}
    pub fn write(text:&str)->bool{BOARD.with(|b|*b.borrow_mut()=text.into());true}
}
pub use platform::{read,write};

pub fn normalized(text:&str,multiline:bool)->String{
    text.replace("\r\n","\n").replace('\r',"\n").chars().map(|c|match c{
        '\t'=>' ',
        '\n' if !multiline=>' ',
        _=>c,
    }).filter(|c|!c.is_control() || *c=='\n').collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{clipboard_key,edit_keys};
    use winit::keyboard::{Key,KeyCode,PhysicalKey};
    #[test]
    fn paste_preserves_selection_on_empty_and_normalizes_lines(){
        let mut buf="keep".to_owned();
        let mut caret=0;
        let mut all=true;
        let paste=Key::Character("v".into());
        write("");
        edit_keys(&mut buf,&mut caret,&mut all,&paste,None,true,false,false,true);
        assert_eq!(buf,"keep");
        assert!(all);
        write("Café\r\nSão Paulo");
        edit_keys(&mut buf,&mut caret,&mut all,&paste,None,true,false,false,true);
        assert_eq!(buf,"Café\nSão Paulo");
        assert_eq!(normalized("a\rb\r\nc",false),"a b c");
        assert_eq!(clipboard_key(&Key::Character("V".into()),PhysicalKey::Code(KeyCode::KeyV)),paste);
        assert_eq!(clipboard_key(&Key::Character("\u{16}".into()),PhysicalKey::Code(KeyCode::KeyV)),paste);
    }
}
