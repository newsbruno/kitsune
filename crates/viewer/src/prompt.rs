//! The prompt's wrapped rows are a view of the draft. Soft breaks never
//! become part of the text copied to the clipboard or sent to the builder.
use super::*;

struct Row {
    bytes: std::ops::Range<usize>,
    start: usize,
    len: usize,
}

pub(super) struct Prompt {
    pub caret: usize,
    source: String,
    width: f64,
    size: f64,
    rows: Vec<Row>,
    pub visible: usize,
    pub top: f64,
    pub area: Rect,
    pub track: Rect,
    pub drag: Option<f64>,
    pub follow: bool,
}

impl Default for Prompt {
    fn default() -> Self {
        Self {
            caret: usize::MAX, source: String::new(), width: 0., size: 0.,
            rows: vec![], visible: 2, top: 0., area: Rect::ZERO, track: Rect::ZERO,
            drag: None, follow: true,
        }
    }
}

impl Prompt {
    pub fn layout(&mut self, text: &str, fonts: &Fonts, size: f64, width: f64, limit: usize) {
        if self.source != text || self.width != width || self.size != size {
            let changed = self.source != text;
            let anchor = self.rows.get(self.top.floor() as usize).map_or(0, |r| r.start);
            self.rows.clear();
            self.source.clear();
            self.source.push_str(text);
            self.width = width;
            self.size = size;
            let mut widths = HashMap::new();
            let mut byte = 0;
            let mut start = 0;
            for paragraph in text.split('\n') {
                let mut rest = paragraph;
                loop {
                    let mut used = 0.;
                    let mut last_space = None;
                    let mut end = rest.len();
                    for (i, ch) in rest.char_indices() {
                        used += *widths.entry(ch).or_insert_with(|| fonts.width(ch.encode_utf8(&mut [0;4]),size));
                        if used > width && i > 0 {
                            end = last_space.unwrap_or(i);
                            break
                        }
                        if ch.is_whitespace() {last_space = Some(i + ch.len_utf8());}
                    }
                    let len = rest[..end].chars().count();
                    self.rows.push(Row {bytes:byte..byte+end, start, len});
                    start += len;
                    byte += end;
                    rest = &rest[end..];
                    if rest.is_empty(){break}
                }
                start += 1;
                byte += 1;
            }
            if changed {self.follow = true;}
            else if !self.follow {self.top = self.row_at(anchor) as f64;}
        }
        let visible = self.rows.len().clamp(2,limit.max(2));
        self.visible = visible;
        if self.follow {
            let row = self.row_at(self.caret);
            self.top = self.top.clamp((row+1).saturating_sub(visible) as f64,row as f64);
        }
        self.top = self.top.clamp(0.,self.max_scroll());
    }

    pub fn count(&self)->usize {self.rows.len()}
    pub fn line(&self,i:usize)->&str {&self.source[self.rows[i].bytes.clone()]}
    pub fn max_scroll(&self)->f64 {self.rows.len().saturating_sub(self.visible) as f64}
    fn row_at(&self,caret:usize)->usize {
        self.rows.partition_point(|r| r.start<=caret).saturating_sub(1)
    }
    pub fn cursor(&self)->(usize,&str) {
        let i=self.row_at(self.caret);
        let line=self.line(i);
        let col=self.caret.saturating_sub(self.rows[i].start);
        let n=line.char_indices().nth(col).map_or(line.len(),|(b,_)|b);
        (i,&line[..n])
    }
    pub fn scroll(&mut self,dy:f64) {
        self.follow=false;
        self.top=(self.top-dy/(self.size*1.3)).clamp(0.,self.max_scroll());
    }
    pub fn thumb(&self)->Rect {
        let height=self.track.height();
        let len=(height*self.visible as f64/self.count() as f64).max(self.size).min(height);
        let y=self.track.y0+(height-len)*self.top/self.max_scroll().max(1.);
        Rect::new(self.track.x0,y,self.track.x1,y+len)
    }
    pub fn move_thumb(&mut self,y:f64) {
        let Some(delta)=self.drag else{return};
        self.follow=false;
        let travel=(self.track.height()-self.thumb().height()).max(1.);
        self.top=((y-delta-self.track.y0)/travel).clamp(0.,1.)*self.max_scroll();
    }
    pub fn click(&mut self,pt:Point,fonts:&Fonts) {
        if !self.area.contains(pt) || self.rows.is_empty(){return}
        let i=(((pt.y-self.area.y0)/(self.size*1.3)+self.top) as usize).min(self.rows.len()-1);
        let mut x=self.area.x0;
        let mut col=0;
        for c in self.line(i).chars(){
            let w=fonts.width(c.encode_utf8(&mut [0;4]),self.size);
            if pt.x<x+w/2.{break}
            x+=w;
            col+=1;
        }
        self.caret=self.rows[i].start+col;
        self.follow=true;
    }
    pub fn navigate(&mut self,key:&Key,cmd:bool)->bool{
        let Key::Named(k)=key else{return false};
        if self.rows.is_empty(){return false}
        let i=self.row_at(self.caret);
        let col=self.caret.saturating_sub(self.rows[i].start).min(self.rows[i].len);
        let last=self.rows.len()-1;
        let page=self.visible.saturating_sub(1);
        let target=match k{
            NamedKey::ArrowUp if cmd => {self.caret=0;return true},
            NamedKey::ArrowDown if cmd => {self.caret=usize::MAX;return true},
            NamedKey::ArrowUp=>i.saturating_sub(1),
            NamedKey::ArrowDown=>(i+1).min(last),
            NamedKey::PageUp=>i.saturating_sub(page),
            NamedKey::PageDown=>(i+page).min(last),
            _=>return false,
        };
        let r=&self.rows[target];
        self.caret=r.start+col.min(r.len);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wrapping_preserves_whitespace_and_long_tokens(){
        let mut p=Prompt::default();
        let fonts=Fonts::system();
        let text=format!("   A   B\n\n{}\n São Paulo\n","界".repeat(90));
        p.layout(&text,&fonts,15.,110.,4);
        let combined=(0..p.count()).map(|i|p.line(i)).collect::<String>();
        assert_eq!(combined,text.replace('\n',""));
        assert_eq!(p.line(p.count()-1),"");
        assert_eq!(p.cursor().0,p.count()-1);
        p.scroll(10000.);
        p.layout(&text,&fonts,15.,110.,4);
        assert_eq!(p.top,0.);
    }
}
