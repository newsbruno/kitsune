//! The window. It draws the world through the same commands as the headless renderer,
//! turns pointer and keyboard input into ordinary transactions authored by "human", and
//! overlays what is not world state: who is present, what is proposed, what just changed.
//! It draws only when something changes; idle, it wakes a few times a second to see
//! whether another client wrote to the world file.
mod company;
mod clipboard;
mod prompt;
mod motion;
mod build_status;
mod result;
mod files;
mod gaps;
mod workspace;
use clipboard::{read as clip_get, write as clip_set};
mod intake;
mod password;
mod starters;
mod kitsune;
use medium_kernel::{Ambient, Projection, World, apply_batch, keys_match, project_in, project_with};
use medium_render::{Cmd, FRAME, Face, Fonts, Paint, Painter, Rgba, commands_for, hit, lighten, paint, paint_with, shape, theme_in};
use medium_store::{HUMAN, Presence, Proposal, Store};
use serde_json::{Value as J, json};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};
use vello::kurbo::{Affine, BezPath, Circle, Line, Point, Rect, RoundedRect, Shape, Stroke};
use vello::peniko::color::{AlphaColor, Srgb};
use vello::peniko::{Fill, Gradient};
use vello::util::{RenderContext, RenderSurface};
use vello::{AaConfig, RenderParams, Renderer, RendererOptions, Scene};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, ModifiersState, NamedKey};
use winit::window::{Window, WindowId};

// The viewer's own marks take their colours from the world's theme functions (see `overlays`); only the
// colours that identify participants are fixed here.

/// The person's own marks: Meridian's signal, the one orange in the system.
const YOU: Rgba = [255, 124, 15, 255];
/// Seconds a changed number takes to reach its new value on screen.
const TWEEN: f64 = 0.28;
const HUES: [Rgba; 6] = [[79, 176, 254, 255], [244, 114, 182, 255], [167, 139, 250, 255], [94, 211, 163, 255], [255, 138, 122, 255], [245, 185, 85, 255]];

/// Where the caret is in text broken into lines by `Fonts::wrap`: its line, and the text before it on that
/// line. A break put inside a long word is not a character of the text; one at a space or a new line is.
fn caret_at(buf: &str, set: &str, caret: usize) -> (usize, String) {
    let src: Vec<char> = buf.chars().collect();
    let at = caret.min(src.len());
    let (mut row, mut before, mut i) = (0usize, String::new(), 0usize);
    for ch in set.chars() {
        if i >= at {
            break;
        }
        if ch == '\n' {
            row += 1;
            before.clear();
            if matches!(src.get(i), Some(' ' | '\n')) {
                i += 1;
            }
        } else {
            before.push(ch);
            i += 1;
        }
    }
    (row, before)
}

fn clipboard_key(logical:&Key,physical:winit::keyboard::PhysicalKey)->Key{
    use winit::keyboard::{PhysicalKey::Code,KeyCode::*};
    if let Key::Character(c)=logical{
        let lower=c.to_ascii_lowercase();
        if matches!(lower.as_str(),"c"|"a"|"v"|"x"){return Key::Character(lower.into())}
        if lower.chars().all(|c|c.is_ascii_alphabetic()){return logical.clone()}
    }
    match physical{
        Code(KeyA)=>Key::Character("a".into()), Code(KeyV)=>Key::Character("v".into()),
        Code(KeyX)=>Key::Character("x".into()), Code(KeyC)=>Key::Character("c".into()),
        _=>logical.clone()
    }
}

/// The editing keys every text box shares: ⌘A select all, ⌘C copy, ⌘X cut, ⌘V paste, ⌥⌫ delete a word,
/// ⌘⌫ clear, arrows (⌥ by word, ⌘ to the line's ends), Home and End; with `multiline`, ⇧↩ starts a new line and
/// ↑ ↓ move between lines. `caret` counts characters; anything past the end means the end. A selection is
/// always the whole text, so typing over it replaces it.
#[allow(clippy::too_many_arguments)]
fn edit_keys(buf: &mut String, caret: &mut usize, all: &mut bool, key: &Key, text: Option<&str>, cmd: bool, alt: bool, shift: bool, multiline: bool) {
    let was_all = std::mem::take(all);
    let chars: Vec<char> = buf.chars().collect();
    let n = chars.len();
    let c = (*caret).min(n);
    let byte = |b: &String, i: usize| b.char_indices().nth(i).map_or(b.len(), |(k, _)| k);
    let line_start = |i: usize| chars[..i].iter().rposition(|&ch| ch == '\n').map_or(0, |k| k + 1);
    let line_end = |i: usize| chars[i..].iter().position(|&ch| ch == '\n').map_or(n, |k| i + k);
    let mut insert = |buf: &mut String, t: &str| {
        let (from, to) = if was_all { (0, n) } else { (c, c) };
        let (a, b) = (byte(buf, from), byte(buf, to));
        buf.replace_range(a..b, t);
        *caret = from + t.chars().count();
    };
    match key {
        Key::Character(k) if cmd => match k.as_str() {
            "a" => *all = true,
            "c" => { if !buf.is_empty(){clip_set(buf);} *all = was_all }
            "x" if !buf.is_empty() && clip_set(buf) => { buf.clear(); *caret = 0 }
            "v" => {
                let pasted=clipboard::normalized(&clip_get(),multiline);
                if pasted.is_empty(){*all=was_all;}else{insert(buf,&pasted);}
            }
            _ => *all = was_all,
        },
        Key::Named(NamedKey::Backspace) => {
            if was_all || cmd {
                buf.clear();
                *caret = 0;
            } else if c > 0 {
                let from = if alt {
                    let mut k = c;
                    while k > 0 && chars[k - 1] == ' ' { k -= 1; }
                    while k > 0 && chars[k - 1] != ' ' && chars[k - 1] != '\n' { k -= 1; }
                    k
                } else { c - 1 };
                let (a, b) = (byte(buf, from), byte(buf, c));
                buf.replace_range(a..b, "");
                *caret = from;
            }
        }
        Key::Named(NamedKey::Delete) if c < n => {
            let (a, b) = (byte(buf, c), byte(buf, c + 1));
            buf.replace_range(a..b, "");
            *caret = c;
        }
        Key::Named(NamedKey::ArrowLeft) => {
            *caret = if was_all { 0 } else if cmd { line_start(c) } else if alt {
                let mut k = c;
                while k > 0 && chars[k - 1] == ' ' { k -= 1; }
                while k > 0 && chars[k - 1] != ' ' { k -= 1; }
                k
            } else { c.saturating_sub(1) };
        }
        Key::Named(NamedKey::ArrowRight) => {
            *caret = if was_all { n } else if cmd { line_end(c) } else if alt {
                let mut k = c;
                while k < n && chars[k] == ' ' { k += 1; }
                while k < n && chars[k] != ' ' { k += 1; }
                k
            } else { (c + 1).min(n) };
        }
        Key::Named(NamedKey::Home) => *caret = line_start(c),
        Key::Named(NamedKey::End) => *caret = line_end(c),
        Key::Named(NamedKey::ArrowUp) if multiline => {
            let s0 = line_start(c);
            *caret = if s0 == 0 { 0 } else { let p0 = line_start(s0 - 1); p0 + (c - s0).min(s0 - 1 - p0) };
        }
        Key::Named(NamedKey::ArrowDown) if multiline => {
            let e0 = line_end(c);
            *caret = if e0 >= n { n } else { let s0 = line_start(c); let e1 = line_end(e0 + 1); e0 + 1 + (c - s0).min(e1 - e0 - 1) };
        }
        Key::Named(NamedKey::Enter) if shift && multiline => insert(buf, "\n"),
        _ => {
            if let Some(t) = text.filter(|_| !cmd) {
                let t: String = t.chars().filter(|ch| !ch.is_control()).collect();
                if !t.is_empty() {
                    insert(buf, &t);
                } else {
                    *all = was_all;
                }
            } else {
                *all = was_all;
            }
        }
    }
}

/// The key's name as `keys` fields write it: "k", "enter", "escape", "arrowdown", "/".
fn key_name(key: &Key) -> Option<String> {
    match key {
        Key::Character(c) => Some(c.to_lowercase()),
        Key::Named(NamedKey::Space) => Some(" ".into()),
        Key::Named(n) => Some(format!("{n:?}").to_lowercase()),
        _ => None,
    }
}

/// A picture on the clipboard (a screenshot just taken, an image copied from a page), saved as a file to
/// attach. None when the clipboard holds no picture.
fn clip_picture() -> Option<PathBuf> {
    if !cfg!(target_os = "macos") {
        return None;
    }
    let dir = db_path().parent().unwrap_or(std::path::Path::new(".")).join("files");
    std::fs::create_dir_all(&dir).ok()?;
    let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let file = std::fs::canonicalize(&dir).ok()?.join(format!("pasted-{n}.png"));
    let script = format!("set d to the clipboard as «class PNGf»\nset f to open for access POSIX file \"{}\" with write permission\nwrite d to f\nclose access f", file.display());
    let ok = std::process::Command::new("osascript").arg("-e").arg(script).stderr(std::process::Stdio::null()).status().is_ok_and(|s| s.success());
    (ok && std::fs::metadata(&file).is_ok_and(|m| m.len() > 100)).then_some(file)
}

/// The system's own file chooser. Empty when the person cancels.
fn choose_files(prompt: &str, many: bool) -> Vec<PathBuf> {
    let pick = format!("set fs to choose file with prompt \"{prompt}\"{}", if many { " with multiple selections allowed" } else { "" });
    let out = std::process::Command::new("osascript").args(["-e", &pick, "-e", "set out to \"\"", "-e", "repeat with f in (fs as list)", "-e", "set out to out & POSIX path of f & linefeed", "-e", "end repeat", "-e", "out"]).output();
    out.ok().filter(|o| o.status.success()).map(|o| String::from_utf8_lossy(&o.stdout).lines().map(str::trim).filter(|l| !l.is_empty()).map(PathBuf::from).collect()).unwrap_or_default()
}

fn hue(author: &str) -> Rgba {
    if author == HUMAN {
        return YOU;
    }
    HUES[author.bytes().fold(7usize, |a, b| a.wrapping_mul(31).wrapping_add(b as usize)) % HUES.len()]
}
fn alpha(c: Rgba, a: f64) -> Rgba {
    [c[0], c[1], c[2], (c[3] as f64 * a.clamp(0.0, 1.0)) as u8]
}
/// One colour with a little of another laid over it, staying opaque.
fn lift(base: Rgba, over: Rgba, part: f64) -> Rgba {
    let mix = |a: u8, b: u8| (a as f64 + (b as f64 - a as f64) * part).round() as u8;
    [mix(base[0], over[0]), mix(base[1], over[1]), mix(base[2], over[2]), base[3]]
}
fn rgba(c: Rgba) -> AlphaColor<Srgb> {
    AlphaColor::<Srgb>::from_rgba8(c[0], c[1], c[2], c[3])
}

/// Granted pictures, ready to paint: name to (width, height, pixels).
type Pics = HashMap<String, (u32, u32, vello::peniko::ImageData)>;

struct ScenePainter<'a> {
    scene: &'a mut Scene,
    t: Affine,
    pics: &'a Pics,
}
impl ScenePainter<'_> {
    /// A picture inside `path`; false when there are no pixels by that name.
    fn picture(&mut self, path: &BezPath, img: &medium_render::Img) -> bool {
        let Some((w, h, data)) = self.pics.get(&img.name) else { return false };
        let at = img.placement(*w, *h);
        let brush = vello::peniko::ImageBrush::new(data.clone()).with_quality(vello::peniko::ImageQuality::High).with_alpha(img.alpha as f32);
        self.scene.push_clip_layer(Fill::NonZero, self.t, path);
        self.scene.fill(Fill::NonZero, self.t, &vello::peniko::Brush::Image(brush), Some(at), &(at * Rect::new(0.0, 0.0, *w as f64, *h as f64).to_path(0.1)));
        self.scene.pop_layer();
        true
    }
    fn brush(p: &Paint) -> vello::peniko::Brush {
        match p {
            Paint::Image(i) => rgba(i.back).into(),
            Paint::Solid(c) => rgba(*c).into(),
            Paint::Fade { from, to, color } => Gradient::new_linear(*from, *to).with_stops([rgba(*color), rgba(alpha(*color, 0.0))]).into(),
            Paint::Linear { from, to, stops } => Gradient::new_linear(*from, *to).with_stops(stops.iter().map(|c| rgba(*c)).collect::<Vec<_>>().as_slice()).into(),
        }
    }
}
impl Painter for ScenePainter<'_> {
    fn fill(&mut self, path: &BezPath, p: &Paint) {
        if let Paint::Image(i) = p {
            if self.picture(path, i) {
                return;
            }
        }
        self.scene.fill(Fill::NonZero, self.t, &Self::brush(p), None, path);
    }
    fn stroke(&mut self, path: &BezPath, p: &Paint, width: f64) {
        self.scene.stroke(&Stroke::new(width).with_caps(vello::kurbo::Cap::Round).with_join(vello::kurbo::Join::Round), self.t, &Self::brush(p), None, path);
    }
    fn dashed(&mut self, path: &BezPath, p: &Paint, width: f64, dash: f64) {
        self.scene.stroke(&Stroke::new(width).with_dashes(0.0, [dash, dash]), self.t, &Self::brush(p), None, path);
    }
    fn shadow(&mut self, rect: Rect, radius: f64, blur: f64, color: Rgba) {
        self.scene.draw_blurred_rounded_rect(self.t, rect, rgba(color), radius, blur / 2.0);
    }
    fn push_clip(&mut self, path: &BezPath) {
        self.scene.push_clip_layer(Fill::NonZero, self.t, path);
    }
    fn pop_clip(&mut self) {
        self.scene.pop_layer();
    }
}

struct Gpu {
    cx: RenderContext,
    surface: RenderSurface<'static>,
    renderer: Renderer,
    scene: Scene,
}

/// Camera in space units: a point p is shown at fit(scale * p + offset).
#[derive(Clone, Copy, PartialEq)]
struct Camera {
    scale: f64,
    x: f64,
    y: f64,
}
const HOME: Camera = Camera { scale: 1.0, x: 0.0, y: 0.0 };

struct Tween {
    from: Camera,
    to: Camera,
    start: Instant,
    enter: Option<String>,
}

struct Cursor {
    section:String,
    focus:Option<String>,
    at: Point,
    trail: std::collections::VecDeque<(Point,Instant)>,
    velocity:vello::kurbo::Vec2,
    presence: Presence,
}

/// An agent the window started for a typed request.
struct Job {
    links:Vec<medium_store::links::Link>,
    report:Option<std::fs::File>,
    source:String,
    id: i64,
    agent: String,
    text: String,
    space: String,
    child: std::process::Child,
    started: Instant,
}

#[derive(Clone)]
enum Press {
    Company(company::Action),
    Nothing,
    Go(String),
    Stop(i64),
    Accept(i64),
    Reject(i64),
    /// The control bar: open the ask box, undo the last change, show activity, switch edit mode.
    Ask,
    /// The composer: send what is typed, or choose which installed agent does the work.
    Send,
    Agent,
    Undo,
    Activity,
    Book(workspace::Action),
    Edit,
    /// A suggestion from an agent: take one of its answers (the request it stands for), answer in your own
    /// words, or skip it.
    Suggest(i64, String),
    SuggestOther(i64),
    SuggestSkip(i64),
    SuggestNext,
    SuggestPrev,
    /// A card input that takes a file: open the system's chooser for it.
    SuggestChoose(i64, String),
    /// The composer's two menus: one row of the open one. The plus menu's rows are named.
    PickAgent(Option<String>),
    Plus,
    PlusDo(&'static str),
    SuggestField(i64, String),
    PillToggle,
    /// Opens the suggestion card from its folded chip.
    SuggestOpen,
    /// First run: choose who builds, or copy the command that installs an agent that is missing.
    Choose(String),
    CloseSetup,
    /// Getting an agent ready from the window: its installer, its sign-in, stopping either, and the page it waits on.
    Install(String),
    SignIn(String),
    SetupStop,
    OpenPage(String),
    CopyLink(String),
    /// An application on the home screen: ask to delete it, then really delete it, or think again.
    DeleteApp(String),
    ShareApp(String),
    /// In the share sheet: "github" | "link" | "file" | "picture".
    ShareDo(&'static str),
    ShareClose,
    /// Opens or closes the staff panel.
    Team,
    Theme,
    /// The Settings button and its menu; folding or opening the dock; the first-run choice of agent, again.
    Settings,
    Fold,
    Onboard,
    KeepWorking,
    DeleteYes(String),
    DeleteNo,
    /// The composer: drop the files attached.
    File(files::Action),
    /// The person's decision on a worker asking to run: (space, worker, allowed).
    Worker(String, String, bool),
}

struct Down {
    at: Point,
    cam: Camera,
    entity: Option<String>,
    dragging: bool,
    moved: bool,
    last_commit: Instant,
    /// The suggestion card being moved, and where it had been dragged to when the pointer went down.
    card: Option<(i64, f64, f64)>,
    /// The pointer went down on one of the window's own controls: it presses that, and never pans the world.
    on_ui: bool,
}

// The dock: a tray at the bottom of the window with a row of tabs and, when it is open, the card to type
// in. Folded, only the tabs show. On the home screen the same tray sits in the page, where the prompt is.
const DOCK_INSET:f64=14.;
const DOCK_PAD:f64=6.;
const DOCK_TABS:f64=32.;
const DOCK_GAP:f64=4.;
/// The card with room for two lines.
const DOCK_CARD:f64=110.;
const DOCK_FOLDED:f64=DOCK_PAD+DOCK_TABS+DOCK_PAD;
const DOCK_OPEN:f64=DOCK_PAD+DOCK_TABS+DOCK_GAP+DOCK_CARD+DOCK_PAD;
/// The strip at the top of an application, for the kitsune and Settings.
const CROWN:f64=48.;
/// A running request's line above the dock.
const JOB_ROW:f64=44.;
/// The row a worker's question takes, under the kitsune.
const ASK_ROW:f64=52.;
/// The opening screen: how long the kitsune holds the middle of the window, and how long it takes to leave.
const SPLASH_HOLD:f64=2.4;
const SPLASH_LEAVE:f64=0.85;

fn soften(cmds:&mut [Cmd],scale:f64) {
    for cmd in cmds {
        if let Cmd::Shadow{blur,color,..}=cmd {
            *blur=(*blur).min(12.*scale);
            *color=[16,35,46,(color[3] as f64*0.23).round().min(28.) as u8];
        }
    }
}

struct App {
    private_input:Option<String>,
    password_draft:Option<(String,String,String)>,
    #[cfg(test)]
    viewport:Option<(f64,f64,f64)>,
    window: Option<Arc<Window>>,
    gpu: Option<Gpu>,
    store: Store,
    fonts: Fonts,
    world: World,
    rev: i64,
    data_version: i64,
    record_cursor:i64,
    pics: Pics,
    /// Changes when a picture is granted or revoked.
    pics_stamp: String,
    /// When live values last changed; a change re-reads the world with them laid over it.
    live_stamp: (i64, f64),
    /// Workers waiting for the person's permission: (space, worker, what it wants to do).
    asking_workers: Vec<(String, String, String)>,
    /// Spaces that existed when the person last asked for something, to follow the new one into view.
    spaces_at_ask: Option<(Vec<String>, Instant)>,
    space: String,
    stack: Vec<String>,
    proj: Option<Projection>,
    cmds: Vec<Cmd>,
    cam: Camera,
    tween: Option<Tween>,
    mouse: Point,
    mouse_moved: Instant,
    mods: ModifiersState,
    down: Option<Down>,
    hover: Option<String>,
    inspect: Option<String>,
    /// What the person is typing about the inspected part: what it should do.
    intent: String,
    /// The quick edit the small model reads in what is typed, checked by the kernel on a copy: for which
    /// part, sentence and revision it was worked out, and the edit or why there is none.
    quick: Option<(String, String, i64, Result<medium_quick::Quick, medium_quick::Pass>)>,
    /// When the last key of that sentence was typed: the preview waits for a short pause.
    intent_at: Instant,
    /// The revision a quick edit made, so undoing it at once also takes it back as an example.
    quick_rev: Option<i64>,
    editing: Option<(String, String, String)>,
    /// Where the caret is in the text being edited in place, in characters (past the end means the end).
    caret: usize,
    /// The first line shown of the text being edited, when its box is too short for all of it.
    edit_from: usize,
    /// Then also where the caret is among the lines shown: its line, and the text before it on that line.
    edit_caret: Option<(usize, String)>,
    /// When a key last landed in the text being edited: the caret holds still while typing.
    last_key: Instant,
    pulses: Vec<(String, Instant, Rgba)>,
    cursors: HashMap<String, Cursor>,
    build_feed:Vec<medium_store::build_feed::Step>,
    hover_dirty:bool,
    preferred:Option<String>,
    desk: Option<company::Desk>,
    record_notice: bool,
    company_priority: J,
    workflow_summary:company::WorkflowSummary,
    proposals: Vec<Proposal>,
    history: Vec<(i64, String, String, String)>,
    armed: Option<i64>,
    presses: Vec<(Rect, Press)>,
    message: Option<(String, Instant)>,
    born: Instant,
    /// A request being typed into the window, and the agents started for earlier ones.
    asking: Option<String>,
    prompt: prompt::Prompt,
    sel_all: bool,
    /// How far each scrolling group is scrolled ("space/id"): the person's own view, never stored.
    scrolls: HashMap<String, f64>,
    /// Where each gliding scroll is headed ("space/id"): the wheel moves this, and every frame the shown
    /// offset covers part of the way, so a page slows into place as it does on the web with Lenis.
    glide: HashMap<String, f64>,
    /// The content height last seen for each group that scrolls from its end ("space/id").
    ends: HashMap<String, f64>,
    jobs: Vec<Job>,
    /// The newest lines of the activity stream: (id, seconds ago, author, kind, space, text).
    stream: Vec<(i64, f64, String, String, String, String)>,
    /// Claims currently held on the board, refreshed with the other side tables.
    claims: Vec<medium_store::board::Signal>,
    /// The activity drawer at the right edge, toggled with A.
    drawer: bool,
    book:workspace::Book,
    watches:Vec<workspace::Watch>,
    attention:workspace::Attention,
    budget:J,
    /// None until the window is on screen (the tests have no clock)
    keeper: Option<Keeper>,
    /// when to draw again, for what moves slowly (a caret, a spinner) and need not redraw at full speed
    again: std::cell::Cell<Option<Instant>>,
    /// The staff: workers that start themselves, across every app; whether their panel is open; when they
    /// were last given the chance to start.
    staff: Vec<medium_store::work::Standing>,
    team: bool,
    /// The light theme is on: this window's copy of the world has its theme colours turned light.
    light: bool,
    /// Edit mode: outlines show what the pointer is over, what is selected and what just changed, and a click
    /// on something that is not a control selects it. Off (the default), the space looks and behaves like the
    /// finished application: nothing is outlined.
    edit_mode: bool,
    /// Next steps agents suggest for the space on screen, each shown next to the part it is about.
    suggestions: Vec<medium_store::board::Signal>,
    /// Which of the open suggestions is showing, what the person typed into a card's own inputs, and which
    /// of those inputs has the keyboard.
    sug_at: usize,
    /// Where the suggestion card was drawn this frame, and how far the person has dragged it from where the
    /// window put it: (suggestion, dx, dy).
    sug_card: Option<(i64, Rect)>,
    sug_moved: Option<(i64, f64, f64)>,
    /// The suggestion behind the request that is running, if it came from one.
    taken: Option<i64>,
    sug_vals: HashMap<(i64, String), String>,
    sug_focus: Option<(i64, String)>,
    /// Whether the progress line is opened up to show what the agents are saying and running, and those lines.
    pill_open: bool,
    /// The space whose suggestion card the person opened; elsewhere, in an application, it waits folded.
    sug_open: Option<String>,
    /// The last activity when a build in each space finished: nothing up to it is work still going on.
    finished: HashMap<String, i64>,
    live: (Instant, Vec<String>),
    /// A scripted run (MEDIUM_VIEW_PLAY): its steps, which is next, when that one began, and a picture to take.
    play: Vec<String>,
    play_at: usize,
    play_since: Option<Instant>,
    shot: Option<PathBuf>,
    /// The suggestion the person is answering in their own words: what they type is sent with it.
    about: Option<(i64, String)>,
    /// First run: nobody has chosen who builds yet.
    onboard: bool,
    /// An agent being installed or signed in to, what went wrong the last time, and the agent whose sign-in is
    /// being confirmed after a step ended. `setup_asked` is set once a request was held back for a sign-in.
    setup: Option<medium_store::extra::Setup>,
    setup_said: Option<String>,
    setup_check: Option<String>,
    setup_asked: bool,
    /// The application the person is being asked to confirm deleting.
    deleting: Option<String>,
    /// Files attached to what the person asks next: dropped on the window or chosen in the composer.
    attached: Vec<PathBuf>,
    files:files::Shelf,
    /// The agent the person chose in the composer for what they ask next; none means the engine's own choice.
    agent: Option<String>,
    /// Which of the composer's menus is open: "agent" (who builds) or "plus" (what can be added).
    menu: Option<&'static str>,
    /// The open menu as it was last drawn: its panel, its rows (and whether each can be chosen), and the row
    /// the arrow keys are on.
    /// The application whose share sheet is open, what the sheet last said, and a publish under way.
    sharing: Option<String>,
    share_said: Option<String>,
    share_job: Option<(String, std::process::Child, Instant)>,
    menu_panel: Option<Rect>,
    menu_rows: Vec<(Rect, bool)>,
    menu_at: Option<usize>,
    /// A file is being held over the window, about to be dropped.
    file_over: bool,
    /// A live miniature of the space an agent is building while the person is somewhere else.
    pip: Option<(String, i64, Vec<Cmd>)>,
    last_here: Instant,
    /// the height the page gives its prompt, and what a long request or attached files add to it, in the page's units
    ask_base: f64,
    ask_grown: f64,
    /// the same addition to the floating dock, in pixels
    dock_grown: f64,
    /// the background's dots as they were last drawn, and what they were drawn for
    field: Option<(([f64; 6], f64, f64, Rgba), Scene)>,
    last_sync: Instant,
    syncing: Option<std::process::Child>,
    /// When simulated time last advanced in this window.
    last_step: Instant,
    /// Numbers on their way from an old value to a new one: (entity, field, from, to, since).
    tweens: Vec<(String, String, f64, f64, Instant)>,
    arrived: Instant,
    settling: bool,
    /// Where and when something changed: a ring of the field lights up and spreads from there.
    ripples: Vec<(Point, Instant)>,
    /// When each entity first appeared in this window, for fading it in.
    fresh: HashMap<String, (Instant, String)>,
    last_poll: Instant,
    last_side: Instant,
    last_frame: Instant,
    frames: u64,
    /// The kitsune: the mark on the home screen and at the top of an application. Whether it is moving, and
    /// when the person last did anything, so it comes to rest when they are away.
    fox: kitsune::Fox,
    fox_moving: bool,
    stirred: Instant,
    focused: bool,
    /// The opening screen: when it began.
    splash: Option<Instant>,
    /// The dock: whether the person keeps it open, how far open it is drawn (0 folded, 1 open), and what was
    /// typed when it was folded.
    dock_open: bool,
    dock_t: f64,
    draft: Option<String>,
    /// The room last kept for the chrome, to lay the space out again when it changes; the revision the
    /// window opened at, so Undo shows only once there is something of this sitting to take back.
    laid: f64,
    rev_open: i64,
    /// The activity and staff panels as last drawn: a click outside them closes them.
    side: Vec<Rect>,
    /// A film being made of the window, the pointer drawn into it, and when it last clicked.
    film: Option<Film>,
    pointer: Point,
    clicked: Option<Instant>,
    play_typed: usize,
    fox_shown: bool,
}

/// A name as people read it: "ada" is Ada.
fn nice(name: &str) -> String {
    let mut c = name.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
}

/// What an agent is doing, in a few plain words for its badge. A commit's own summary ("delete crm_small
/// ph_r_header_s, ...") names internal parts, so it becomes the kind of work it is; an agent's own sentence
/// is kept, shortened at a word.
/// Where the quick edits this person confirmed are kept: beside the world.
fn quick_file() -> PathBuf {
    db_path().parent().unwrap_or(std::path::Path::new(".")).join("quick-examples.tsv")
}

fn plain(intent: &str) -> String {
    let t = intent.trim();
    let first = t.split_whitespace().next().unwrap_or("").to_ascii_lowercase();
    let machine = t.contains('_') || t.contains('/') || t.contains('.') && !t.contains(". ") || t.contains(" and ") && t.ends_with("more");
    let work = match first.as_str() {
        "delete" | "remove" => Some("tidying up"),
        "create" | "use" | "space" | "register" => Some("building"),
        "patch" | "set" => Some("adjusting"),
        "activate" => Some("trying it out"),
        "define" | "adopt" => Some("adding a capability"),
        "restore" => Some("going back a step"),
        _ => None,
    };
    if let Some(w) = work {
        return w.to_string();
    }
    if machine {
        return "working".to_string();
    }
    if t.chars().count() <= 30 {
        return t.to_string();
    }
    let mut out = String::new();
    for w in t.split_whitespace() {
        if out.chars().count() + w.chars().count() + 1 > 28 {
            break;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(w);
    }
    if out.is_empty() { "working".to_string() } else { format!("{out}…") }
}

/// The newest things the agents of request `id` said and ran, read from the ends of their command-line logs
/// beside the world: a sentence as it is, a command after a `$`. Claude and Codex write different JSON; both
/// are read, and a line that is not JSON is shown as it is.
fn live_lines(dir: &std::path::Path, id: i64) -> Vec<String> {
    use std::io::{Read, Seek, SeekFrom};
    let mine = |n: &str| n.ends_with(".log") && ["ask", "plan", "advise"].iter().any(|k| n.starts_with(&format!("{k}-{id}.")) || n.starts_with(&format!("{k}-{id}-")));
    let mut files: Vec<(std::time::SystemTime, PathBuf)> = std::fs::read_dir(dir).into_iter().flatten().flatten()
        .filter(|e| mine(&e.file_name().to_string_lossy())).filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path()))).collect();
    files.sort();
    // a command reads without the "cd FOLDER &&" every agent puts in front of it
    let one = |t: &str| {
        let flat = t.split_whitespace().collect::<Vec<_>>().join(" ");
        let shown = if flat.starts_with("cd ") { flat.split_once("&& ").map_or(flat.as_str(), |(_, rest)| rest) } else { flat.as_str() };
        shown.chars().take(160).collect::<String>()
    };
    let mut out = vec![];
    for (_, path) in files.iter().rev().take(3).rev() {
        let Ok(mut f) = std::fs::File::open(path) else { continue };
        let len = f.metadata().map(|m| m.len()).unwrap_or(0);
        let _ = f.seek(SeekFrom::Start(len.saturating_sub(48_000)));
        let mut tail = String::new();
        let mut bytes = vec![];
        let _ = f.read_to_end(&mut bytes);
        tail.push_str(&String::from_utf8_lossy(&bytes));
        for line in tail.lines().skip(if len > 48_000 { 1 } else { 0 }) {
            let Ok(v) = serde_json::from_str::<J>(line) else {
                if !line.trim().is_empty() && !line.trim_start().starts_with('{') {
                    out.push(one(line));
                }
                continue;
            };
            // Claude: an assistant message with text and tool calls
            for c in v["message"]["content"].as_array().into_iter().flatten().filter(|_| v["type"] == "assistant") {
                if let Some(t) = c["text"].as_str().filter(|t| !t.trim().is_empty()) {
                    // an answer written as data (a plan, a batch of parts) is named, not shown raw
                    out.push(if t.trim_start().starts_with(['{', '[']) { "handed in its part of the work".to_string() } else { one(t) });
                } else if c["type"] == "tool_use" {
                    out.push(format!("$ {}", one(c["input"]["command"].as_str().or(c["input"]["file_path"].as_str()).or(c["name"].as_str()).unwrap_or("tool"))));
                }
            }
            // Codex: items as they start and finish
            let item = &v["item"];
            if let Some(cmd) = item["command"].as_str().filter(|_| v["type"] == "item.started") {
                out.push(format!("$ {}", one(cmd)));
            } else if let Some(t) = item["text"].as_str().filter(|t| v["type"] == "item.completed" && !t.trim().is_empty()) {
                out.push(if t.trim_start().starts_with(['{', '[']) { "handed in its part of the work".to_string() } else { one(t) });
            }
        }
    }
    out.dedup();
    out.split_off(out.len().saturating_sub(10))
}

/// An agent's own mark, centred on `at`: Claude's spark in its colour, OpenAI's knot for Codex in the ink given.
fn agent_mark(out: &mut Vec<Cmd>, agent: &str, at: Point, size: f64, ink: Rgba) {
    static MARKS: std::sync::OnceLock<(BezPath, BezPath)> = std::sync::OnceLock::new();
    let (claude, openai) = MARKS.get_or_init(|| (BezPath::from_svg(CLAUDE_MARK).unwrap_or_default(), BezPath::from_svg(OPENAI_MARK).unwrap_or_default()));
    let place = Affine::translate((at.x - size / 2.0, at.y - size / 2.0)) * Affine::scale(size / 24.0);
    if agent == "claude" {
        out.push(shape(place * claude.clone(), Some(Paint::Solid([217, 119, 87, if ink[3] < 200 { 150 } else { 255 }])), None));
    } else if agent == "codex" {
        out.push(shape(place * openai.clone(), Some(Paint::Solid(ink)), None));
    } else {
        out.push(shape(Circle::new(at, size * 0.36).to_path(0.1), None, Some((Paint::Solid(ink), size * 0.085))));
    }
}
/// The address an application was published at from this machine, if it was.
fn published_url(space: &str) -> Option<String> {
    std::fs::read_to_string(medium_store::extra::home().join(".medium").join("apps").join(space).join(".git").join("medium_url")).ok().map(|u| u.trim().to_string()).filter(|u| !u.is_empty())
}

/// The makers' own marks, each drawn in a 24-point box: Claude's spark and OpenAI's knot (for Codex).
const CLAUDE_MARK: &str = "m4.7144 15.9555 4.7174-2.6471.079-.2307-.079-.1275h-.2307l-.7893-.0486-2.6956-.0729-2.3375-.0971-2.2646-.1214-.5707-.1215-.5343-.7042.0546-.3522.4797-.3218.686.0608 1.5179.1032 2.2767.1578 1.6514.0972 2.4468.255h.3886l.0546-.1579-.1336-.0971-.1032-.0972L6.973 9.8356l-2.55-1.6879-1.3356-.9714-.7225-.4918-.3643-.4614-.1578-1.0078.6557-.7225.8803.0607.2246.0607.8925.686 1.9064 1.4754 2.4893 1.8336.3643.3035.1457-.1032.0182-.0728-.164-.2733-1.3539-2.4467-1.445-2.4893-.6435-1.032-.17-.6194c-.0607-.255-.1032-.4674-.1032-.7285L6.287.1335 6.6997 0l.9957.1336.419.3642.6192 1.4147 1.0018 2.2282 1.5543 3.0296.4553.8985.2429.8318.091.255h.1579v-.1457l.1275-1.706.2368-2.0947.2307-2.6957.0789-.7589.3764-.9107.7468-.4918.5828.2793.4797.686-.0668.4433-.2853 1.8517-.5586 2.9021-.3643 1.9429h.2125l.2429-.2429.9835-1.3053 1.6514-2.0643.7286-.8196.85-.9046.5464-.4311h1.0321l.759 1.1293-.34 1.1657-1.0625 1.3478-.8804 1.1414-1.2628 1.7-.7893 1.36.0729.1093.1882-.0183 2.8535-.607 1.5421-.2794 1.8396-.3157.8318.3886.091.3946-.3278.8075-1.967.4857-2.3072.4614-3.4364.8136-.0425.0304.0486.0607 1.5482.1457.6618.0364h1.621l3.0175.2247.7892.522.4736.6376-.079.4857-1.2142.6193-1.6393-.3886-3.825-.9107-1.3113-.3279h-.1822v.1093l1.0929 1.0686 2.0035 1.8092 2.5075 2.3314.1275.5768-.3218.4554-.34-.0486-2.2039-1.6575-.85-.7468-1.9246-1.621h-.1275v.17l.4432.6496 2.3436 3.5214.1214 1.0807-.17.3521-.6071.2125-.6679-.1214-1.3721-1.9246L14.38 17.959l-1.1414-1.9428-.1397.079-.674 7.2552-.3156.3703-.7286.2793-.6071-.4614-.3218-.7468.3218-1.4753.3886-1.9246.3157-1.53.2853-1.9004.17-.6314-.0121-.0425-.1397.0182-1.4328 1.9672-2.1796 2.9446-1.7243 1.8456-.4128.164-.7164-.3704.0667-.6618.4008-.5889 2.386-3.0357 1.4389-1.882.929-1.0868-.0062-.1579h-.0546l-6.3385 4.1164-1.1293.1457-.4857-.4554.0608-.7467.2307-.2429 1.9064-1.3114Z";
const GITHUB_MARK: &str = "M12 .297c-6.63 0-12 5.373-12 12 0 5.303 3.438 9.8 8.205 11.385.6.113.82-.258.82-.577 0-.285-.01-1.04-.015-2.04-3.338.724-4.042-1.61-4.042-1.61C4.422 18.07 3.633 17.7 3.633 17.7c-1.087-.744.084-.729.084-.729 1.205.084 1.838 1.236 1.838 1.236 1.07 1.835 2.809 1.305 3.495.998.108-.776.417-1.305.76-1.605-2.665-.3-5.466-1.332-5.466-5.93 0-1.31.465-2.38 1.235-3.22-.135-.303-.54-1.523.105-3.176 0 0 1.005-.322 3.3 1.23.96-.267 1.98-.399 3-.405 1.02.006 2.04.138 3 .405 2.28-1.552 3.285-1.23 3.285-1.23.645 1.653.24 2.873.12 3.176.765.84 1.23 1.91 1.23 3.22 0 4.61-2.805 5.625-5.475 5.92.42.36.81 1.096.81 2.22 0 1.606-.015 2.896-.015 3.286 0 .315.21.69.825.57C20.565 22.092 24 17.592 24 12.297c0-6.627-5.373-12-12-12";
const OPENAI_MARK: &str = "M22.2819 9.8211a5.9847 5.9847 0 0 0-.5157-4.9108 6.0462 6.0462 0 0 0-6.5098-2.9A6.0651 6.0651 0 0 0 4.9807 4.1818a5.9847 5.9847 0 0 0-3.9977 2.9 6.0462 6.0462 0 0 0 .7427 7.0966 5.98 5.98 0 0 0 .511 4.9107 6.051 6.051 0 0 0 6.5146 2.9001A5.9847 5.9847 0 0 0 13.2599 24a6.0557 6.0557 0 0 0 5.7718-4.2058 5.9894 5.9894 0 0 0 3.9977-2.9001 6.0557 6.0557 0 0 0-.7475-7.0729zm-9.022 12.6081a4.4755 4.4755 0 0 1-2.8764-1.0408l.1419-.0804 4.7783-2.7582a.7948.7948 0 0 0 .3927-.6813v-6.7369l2.02 1.1686a.071.071 0 0 1 .038.052v5.5826a4.504 4.504 0 0 1-4.4945 4.4944zm-9.6607-4.1254a4.4708 4.4708 0 0 1-.5346-3.0137l.142.0852 4.783 2.7582a.7712.7712 0 0 0 .7806 0l5.8428-3.3685v2.3324a.0804.0804 0 0 1-.0332.0615L9.74 19.9502a4.4992 4.4992 0 0 1-6.1408-1.6464zM2.3408 7.8956a4.485 4.485 0 0 1 2.3655-1.9728V11.6a.7664.7664 0 0 0 .3879.6765l5.8144 3.3543-2.0201 1.1685a.0757.0757 0 0 1-.071 0l-4.8303-2.7865A4.504 4.504 0 0 1 2.3408 7.872zm16.5963 3.8558L13.1038 8.364 15.1192 7.2a.0757.0757 0 0 1 .071 0l4.8303 2.7913a4.4944 4.4944 0 0 1-.6765 8.1042v-5.6772a.79.79 0 0 0-.407-.667zm2.0107-3.0231l-.142-.0852-4.7735-2.7818a.7759.7759 0 0 0-.7854 0L9.409 9.2297V6.8974a.0662.0662 0 0 1 .0284-.0615l4.8303-2.7866a4.4992 4.4992 0 0 1 6.6802 4.66zM8.3065 12.863l-2.02-1.1638a.0804.0804 0 0 1-.038-.0567V6.0742a4.4992 4.4992 0 0 1 7.3757-3.4537l-.142.0805L8.704 5.459a.7948.7948 0 0 0-.3927.6813zm1.0976-2.3654l2.602-1.4998 2.6069 1.4998v2.9994l-2.5974 1.4997-2.6067-1.4997Z";

/// Starts `medium work` in the background unless a runner is already working on this world.
fn start_runner() {
    let pid = std::fs::read_to_string(db_path().with_extension("work.pid")).ok().and_then(|t| t.trim().parse::<u32>().ok());
    if pid.is_some_and(|p| std::process::Command::new("kill").args(["-0", &p.to_string()]).stderr(std::process::Stdio::null()).status().is_ok_and(|s| s.success())) {
        return;
    }
    start_runner_anyway();
}
fn start_runner_anyway() {
    use std::os::unix::process::CommandExt;
    let me = medium_store::extra::home().join("medium");
    let mut cmd = std::process::Command::new(&me);
    cmd.arg("work").process_group(0).stdin(std::process::Stdio::null());
    if let Ok(f) = std::fs::File::create(db_path().with_extension("work.log")) {
        if let Ok(f2) = f.try_clone() {
            cmd.stdout(f).stderr(f2);
        }
    }
    let _ = cmd.spawn();
}

fn db_path() -> PathBuf {
    std::env::var_os("MEDIUM_DB").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(".medium/world.db"))
}

impl App {
    fn new(space: String) -> Result<App, medium_kernel::Reject> {
        let path = db_path();
        let seed = match std::env::var_os("MEDIUM_SEED") {
            Some(p) if !path.exists() => std::fs::read_to_string(p).ok(),
            _ => None,
        };
        let mut store = Store::open(&path, seed.as_deref())?;
        // the keeper does it, so that no click waits for the disk
        store.folds_elsewhere();
        // an older world gets the capabilities the engine's starter library has gained since it was made
        if let Some(seed) = std::env::var_os("MEDIUM_SEED").and_then(|p| std::fs::read_to_string(p).ok()) {
            let _ = store.adopt_library(&seed);
            let _ = store.adopt_home_words(&seed);
            let _ = store.adopt_home(&seed);
        }
        // what the person at this window chooses and types on a screen is their own view, as in a browser
        store.keep_own_view(true);
        let (rev, mut world) = store.read_live()?;
        let light = !db_path().with_extension("dark").exists();
        if light {
            lighten(&mut world);
        }
        let space = if world.spaces.contains_key(&space) { space } else { "origin".to_string() };
        let now = Instant::now();
        let mut app = App {
            private_input:None,password_draft:None,
            #[cfg(test)]
            viewport:None,
            workflow_summary:Default::default(),
            window: None, gpu: None, pics: HashMap::new(), pics_stamp: "none yet".into(), data_version: store.data_version(), record_cursor:store.record_cursor().unwrap_or(-1), live_stamp: store.live_stamp(), asking_workers: vec![], spaces_at_ask: None, store, fonts: Fonts::system(), world, rev, space, stack: vec![], proj: None, cmds: vec![],
            // (self-check: MEDIUM_VIEW_ZOOM opens zoomed, to see what a zoomed window shows)
            cam: std::env::var("MEDIUM_VIEW_ZOOM").ok().and_then(|z| z.parse::<f64>().ok()).map_or(HOME, |z| Camera { scale: z, ..HOME }), tween: None, mouse: Point::ZERO, mouse_moved: now - Duration::from_secs(60), mods: ModifiersState::empty(), down: None, hover: None, inspect: None, intent: String::new(), quick: None, intent_at: now, quick_rev: None, editing: None, caret: usize::MAX, edit_from: 0, edit_caret: None, last_key: now,
            pulses: vec![], build_feed:vec![], cursors: HashMap::new(), hover_dirty:false, preferred:medium_store::extra::chosen_agent(), desk: None, record_notice: false, company_priority:J::Null, proposals: vec![], history: vec![], armed: None, presses: vec![], message: None, born: now, prompt: prompt::Prompt::default(), asking: std::env::var("MEDIUM_VIEW_ASK").ok(), // (self-check: open with the composer showing this text)
             sel_all: false, scrolls: HashMap::new(), glide: HashMap::new(), ends: HashMap::new(), jobs: vec![], stream: vec![], claims: vec![], drawer: false,book:Default::default(),watches:vec![],attention:Default::default(), budget:J::Null, keeper: None, again: Default::default(), staff: vec![], team: false, light, edit_mode: false, suggestions: vec![], sug_card: None, sug_moved: None, sug_at: 0, finished: HashMap::new(), taken: None, sug_vals: HashMap::new(), sug_focus: None, pill_open: false, sug_open: std::env::var("MEDIUM_VIEW_SUGGESTION").ok().map(|_| String::new()), live: (now - Duration::from_secs(60), vec![]), play: std::env::var("MEDIUM_VIEW_PLAY").ok().map(|p| p.split(';').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect()).unwrap_or_default(), play_at: 0, play_since: None, shot: None, about: None, deleting: None, attached: vec![], files:files::Shelf::default(),
            // (self-check: MEDIUM_VIEW_ONBOARD opens on the first-run choice)
            onboard: std::env::var("MEDIUM_VIEW_ONBOARD").is_ok(), setup: None, setup_said: None, setup_check: None, setup_asked: false, agent: None, menu: None, sharing: None, share_said: None, share_job: None, menu_panel: None, menu_rows: vec![], menu_at: None, file_over: false, pip: None, field: None, ask_base: DOCK_OPEN, ask_grown: 0.0, dock_grown: 0.0, last_here: now - Duration::from_secs(60), last_sync: now, syncing: None, last_step: now, tweens: vec![], arrived: now, settling: true, ripples: vec![], fresh: HashMap::new(), last_poll: now, last_side: now, last_frame: now, frames: 0,
            fox: kitsune::Fox::default(), fox_moving: false, stirred: now, focused: true, splash: None,
            dock_open: !db_path().with_extension("folded").exists(), dock_t: 0.0, draft: None, laid: 0.0, rev_open: rev, side: vec![], film: None, pointer: Point::new(-40.0, -40.0), clicked: None, play_typed: 0, fox_shown: false,
        };
        // the opening screen, except where a script or a self-check drives the window
        let scripted = cfg!(test) || ["MEDIUM_VIEW_PLAY", "MEDIUM_VIEW_SHOT", "MEDIUM_VIEW_FRAMES"].iter().any(|k| std::env::var_os(k).is_some());
        if !scripted || std::env::var_os("MEDIUM_VIEW_SPLASH").is_some() {
            app.splash = Some(now);
        }
        app.step_dock(0.0);
        // the small model that reads quick edits is trained once, off to the side, from the engine's own
        // sentences and the edits this person confirmed before
        let own = std::fs::read_to_string(quick_file()).map(|t| medium_quick::parse_examples(&t)).unwrap_or_default();
        std::thread::spawn(move || { medium_quick::model_with(&own); });
        // for the self-check: open with an object inspected
        app.inspect = std::env::var("MEDIUM_VIEW_INSPECT").ok();
        // for the self-check: open asking to delete an application, or with a file attached
        app.deleting = std::env::var("MEDIUM_VIEW_DELETE").ok();
        if let Ok(f) = std::env::var("MEDIUM_VIEW_FILE") {
            app.stage_file(PathBuf::from(f));
        }
        // for the self-check: a request that looks as if it is running, to see the progress line
        app.pill_open = std::env::var("MEDIUM_VIEW_LIVE").is_ok();
        if let Some(n) = std::env::var("MEDIUM_VIEW_SUGGESTION").ok().and_then(|n| n.parse::<usize>().ok()) {
            app.sug_at = n;
        }
        if std::env::var("MEDIUM_VIEW_JOB").is_ok() {
            if let Ok(child) = std::process::Command::new("sleep").arg("20").spawn() {
                let space = app.space.clone();
                app.jobs.push(Job { links:vec![],report:None,source:String::new(),id: -9, agent: medium_store::extra::which_agent().unwrap_or_default(), text: String::new(), space, child, started: Instant::now() });
            }
        }
        app.rebuild(false);
        app.refresh_side_tables();
        app.refresh_company_priority();
        Ok(app)
    }

    /// 0 just after arriving in a space, 1 once its figures have assembled.
    fn settle(&self) -> f64 {
        (self.arrived.elapsed().as_secs_f64() / 0.7).min(1.0)
    }
    fn time(&self) -> f64 {
        self.born.elapsed().as_secs_f64()
    }
    /// Starts installing an agent or signing in to it, in place of whatever step was running.
    fn begin_setup(&mut self, agent: &str, step: medium_store::extra::SetupStep) {
        use medium_store::extra::{Setup, SetupStep};
        self.setup = None;
        self.setup_check = None;
        match if step == SetupStep::Install { Setup::install(agent) } else { Setup::sign_in(agent) } {
            Ok(s) => {
                self.setup = Some(s);
                self.setup_said = None;
            }
            Err(why) => self.setup_said = Some(why),
        }
        self.redraw();
    }

    /// Moves the step along: what to show for it now (agent, step, its last words, the page it waits on).
    /// An install that ends goes on to the sign-in by itself; a sign-in that ends makes the agent the builder.
    fn step_setup(&mut self) -> Option<(String, medium_store::extra::SetupStep, String, Option<String>)> {
        use medium_store::extra::{self, SetupProgress, SetupStep};
        if let Some(agent) = self.setup_check.clone() {
            self.soon(200);
            if extra::readiness_pending(&agent) {
                return None;
            }
            self.setup_check = None;
            let installed = extra::installed_agents().contains(&agent);
            match extra::readiness(&agent) {
                None if installed => self.setup_check = Some(agent),
                None => self.setup_said = Some(format!("The installer finished, but {} is not where Kitsune looks for it. Close Kitsune and open it again.", nice(&agent))),
                Some(true) => {
                    extra::choose_agent(&agent);
                    self.say(format!("{} is ready.", nice(&agent)));
                    self.preferred = Some(agent.clone());
                    self.agent = Some(agent);
                    self.setup_said = None;
                    self.onboard = false;
                }
                Some(false) if self.setup_said.is_none() => self.begin_setup(&agent, SetupStep::SignIn),
                Some(false) => {}
            }
            return None;
        }
        let s = self.setup.as_mut()?;
        let (agent, step) = (s.agent.clone(), s.step);
        match s.poll() {
            SetupProgress::Working { line, url } => {
                self.soon(300);
                Some((agent, step, line, url))
            }
            SetupProgress::Done => {
                self.setup = None;
                extra::widen_path();
                extra::forget_readiness(&agent);
                // after a sign-in that did not take, say so instead of opening the page again
                self.setup_said = (step == SetupStep::SignIn).then(|| format!("{} did not finish signing in. Try again.", nice(&agent)));
                self.setup_check = Some(agent);
                self.soon(100);
                None
            }
            SetupProgress::Failed(why) => {
                self.setup = None;
                self.setup_said = Some(format!("{} {}: {why}", if step == SetupStep::Install { "Could not install" } else { "Could not sign in to" }, nice(&agent)));
                None
            }
        }
    }

    fn say(&mut self, m: impl Into<String>) {
        self.message = Some((m.into(), Instant::now()));
    }
    fn redraw(&self) {
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }

    /// Re-projects the current space. With `mark`, entities whose resolved values changed get a brief pulse.
    /// The button goes down: on a part that drags, the drag starts.
    fn pressed_at(&mut self, at: Point) {
        let entity = self.entity_at(at).filter(|_| !self.presses.iter().any(|(r, _)| r.contains(at)));
        let dragging = entity.as_deref().and_then(|id| self.node(id)).is_some_and(|n| n.get("drag").is_some());
        let card = self.sug_card.filter(|(_, r)| r.contains(at)).map(|(id, _)| match self.sug_moved { Some((m, dx, dy)) if m == id => (id, dx, dy), _ => (id, 0.0, 0.0) });
        let on_ui = self.presses.iter().any(|(r, _)| r.contains(at));
        self.down = Some(Down { at, cam: self.cam, entity: entity.clone(), dragging, moved: false, last_commit: Instant::now() - Duration::from_secs(1), card, on_ui });
        if dragging {
            self.drag_entity(&entity.unwrap(), at, false);
        } else if self.proj.as_ref().is_some_and(|p| p.uses_pointer) {
            self.rebuild(false);
        }
    }

    /// The button comes up: the end of a drag, or a click.
    fn released_at(&mut self, at: Point) {
        let mut clock = Clock::start();
        if let Some(d) = self.down.take() {
            if d.dragging {
                if let Some(id) = &d.entity {
                    self.drag_entity(id, at, true);
                }
            } else if !d.moved || (d.on_ui && d.card.is_none()) {
                // a press on a control counts even if the hand slipped a little on the way up
                self.click(at, self.mods.alt_key());
            }
            if self.proj.as_ref().is_some_and(|p| p.uses_pointer) {
                self.rebuild(false);
            }
        }
        clock.between("click");
    }

    /// The pointer is here now: what it is over, what it drags.
    fn pointer_at(&mut self, at: Point) {
        self.mouse = at;
        if self.prompt.drag.is_some(){
            self.prompt.move_thumb(at.y);
            self.redraw();
            return
        }
        self.mouse_moved = Instant::now();
        self.stirred = self.mouse_moved;
        let mut drag_commit: Option<String> = None;
        let fit_k = self.fit().as_coeffs()[0];
        let fills = self.fills_window();
        if let Some(d) = &mut self.down {
            if (at - d.at).hypot() > 4.0 {
                d.moved = true;
            }
            if d.dragging {
                if d.last_commit.elapsed() > Duration::from_millis(8) {
                    d.last_commit = Instant::now();
                    drag_commit = d.entity.clone();
                }
            } else if let (true, Some((id, dx, dy))) = (d.moved, d.card) {
                self.sug_moved = Some((id, dx + at.x - d.at.x, dy + at.y - d.at.y));
            } else if d.moved && !d.on_ui && !fills {
                self.cam.x = d.cam.x + (at.x - d.at.x) / fit_k;
                self.cam.y = d.cam.y + (at.y - d.at.y) / fit_k;
                self.tween = None;
            }
        } else {
            // what lies under one of the window's own controls (an open menu, a card) is not pointed at
            let now = if self.presses.iter().any(|(r, _)| r.contains(at)) { None } else { self.entity_at(at) };
            if self.menu_at.is_some() && self.menu_rows.iter().any(|(r, _)| r.contains(at)) {
                self.menu_at = None;
            }
            if now != self.hover {
                self.hover = now;
                if self.proj.as_ref().is_some_and(|p| p.uses_pointer) {
                    self.hover_dirty=true;
                }
            }
        }
        if let Some(id) = drag_commit {
            self.drag_entity(&id, at, false);
        }
        self.redraw();
    }

    fn rebuild(&mut self, mark: bool) {
        let Ok(nodes) = self.world.space(&self.space) else { return };
        let starters=if self.space=="origin" && !self.edit_mode {starters::home(nodes,self.size().1/self.dpi()<750.,self.light)}else{None};
        let nodes=starters.as_ref().unwrap_or(nodes);
        // the prompt in the page is the window's dock: the same corners, and as tall as what is being written needs, so
        // the cards under it move down instead of disappearing behind it
        let roomy;
        let nodes = if self.space == "origin" && !self.edit_mode && nodes.contains_key("ask_box") {
            let mut copy = nodes.clone();
            self.ask_base = copy["ask_box"]["h"].as_f64().unwrap_or(DOCK_OPEN);
            copy["ask_box"]["h"] = json!(self.ask_base + self.ask_grown);
            copy["ask_box"]["radius"] = json!(12.0 * self.ask_base / DOCK_OPEN);
            roomy = copy;
            &roomy
        } else {
            nodes
        };
        // numbers that just changed are shown part of the way there, so values roll and shapes glide
        self.tweens.retain(|t| t.4.elapsed().as_secs_f64() < TWEEN);
        let blended;
        let nodes = if self.tweens.is_empty() {
            nodes
        } else {
            let mut copy = nodes.clone();
            for (id, field, from, to, since) in &self.tweens {
                let k = (since.elapsed().as_secs_f64() / TWEEN).min(1.0);
                let e = 1.0 - (1.0 - k).powi(3);
                let mut v = from + (to - from) * e;
                if from.fract() == 0.0 && to.fract() == 0.0 {
                    v = v.round();
                }
                if let Some(n) = copy.get_mut(id).and_then(J::as_object_mut) {
                    n.insert(field.clone(), json!(v));
                }
            }
            blended = copy;
            &blended
        };
        // typing shows where it is typed, as it is typed: the part being edited draws the text so far in its
        // own face, size and colour, and the state it writes holds it too, so everything that reads that state
        // (a placeholder, a send button that wakes up, a counter, a filtered list) answers on every key
        let mut protected;
        let nodes=if self.private_edit() || self.password_draft.is_some(){
            protected=nodes.clone();
            self.hide_password(&mut protected);
            &protected
        }else{nodes};
        let typed;
        let nodes = match &self.editing {
            Some((id, target, buf)) if nodes.contains_key(id) && !self.private_edit() => {
                let mut copy = nodes.clone();
                if let Some(n) = copy.get_mut(id).and_then(J::as_object_mut) {
                    n.insert("text".into(), json!(buf));
                    n.remove("lines");
                }
                if let Some(n) = copy.get_mut(target).and_then(J::as_object_mut).filter(|n| n.get("value").is_some_and(J::is_string)) {
                    n.insert("value".into(), json!(buf));
                }
                typed = copy;
                &typed
            }
            _ => nodes,
        };
        let amb = self.ambient();
        let mut first = project_in(nodes, &self.world.library, self.time(), &self.fonts, &amb);
        // typed text taller than the box it is in (a one-line input, a composer of fixed height) shows the
        // lines around the caret, as a text box does, instead of spilling out of the box
        self.edit_from = 0;
        self.edit_caret = None;
        let windowed;
        if let (Some((id, _, buf)), Ok(p)) = (&self.editing, &first) {
            let masked;
            let buf=if self.private_edit(){masked=password::mask(buf);&masked}else{buf};
            if let Some(&e) = p.index.get(id.as_str()) {
                let size = p.num(e, "size", 16.0);
                let face = Face::of(medium_kernel::layout::Font::of(p, e), p.num(e, "weight", 400.0), 0.0);
                let wrap = p.wrap[e].unwrap_or(0.0);
                let set = if wrap > 0.0 { self.fonts.wrap(buf, size, face, wrap) } else { buf.clone() };
                let lines: Vec<&str> = set.split('\n').collect();
                let asked = self.world.space(&self.space).ok().and_then(|n| n.get(id)).and_then(|n| n["lines"].as_f64()).filter(|n| *n >= 1.0).map(|n| n as usize);
                let room = p.parent[e].and_then(|g| Some((p.bounds(g)?, p.num(g, "pad", 0.0)))).zip(p.bounds(e)).map(|((gb, pad), tb)| (((gb[3] - pad - tb[1]) / (size * 1.25 * p.placement(e).0) + 0.2).floor() as usize).max(1));
                let most = asked.or(room.filter(|r| *r < lines.len())).unwrap_or(usize::MAX);
                if lines.len() > most {
                    let (row, before) = caret_at(buf, &set, self.caret);
                    let from = (row + 1).saturating_sub(most).min(lines.len() - most);
                    self.edit_from = from;
                    self.edit_caret = Some((row - from, before));
                    let mut copy = nodes.clone();
                    if let Some(n) = copy.get_mut(id).and_then(J::as_object_mut) {
                        n.insert("text".into(), json!(lines[from..from + most].join("\n")));
                    }
                    windowed = copy;
                    first = project_in(&windowed, &self.world.library, self.time(), &self.fonts, &amb);
                }
            }
        }
        match first {
            Ok(mut p) => {
                let prefix = format!("{}/", self.space);
                // a group that scrolls from its end follows new content: when its content changes height,
                // the person's own offset is dropped and it returns to the end
                for e in p.scrolling().filter(|&e| p.scrolls_from_end(e)) {
                    let key = format!("{prefix}{}", p.ids[e]);
                    let tall = p.content_height(e);
                    if self.ends.insert(key.clone(), tall).is_some_and(|was| (was - tall).abs() > 0.5) {
                        self.scrolls.remove(&key);
                        self.glide.remove(&key);
                    }
                }
                for (key, off) in &mut self.scrolls {
                    if let Some(&e) = key.strip_prefix(&prefix).and_then(|id| p.index.get(id)) {
                        // A taller window or shorter page can put the old offset beyond the end.
                        let end=(p.content_height(e)-p.geom(e).3).max(0.);
                        *off=off.clamp(0.,end);
                        if let Some(goal)=self.glide.get_mut(key){*goal=goal.clamp(0.,end);}
                        p.offsets.insert(e, *off);
                    }
                }
                if mark {
                    if let Some(old) = &self.proj {
                        let who = self.history.first().map_or([255, 255, 255, 120], |h| hue(&h.1));
                        // what changed is only pointed out while building
                        let changed: Vec<String> = if self.edit_mode { p.ids.iter().enumerate().filter(|(e, id)| old.row(id) != Some(p.rows[*e].as_slice())).map(|(_, id)| id.clone()).collect() } else { vec![] };
                        let now = Instant::now();
                        let author = self.history.first().map_or(String::new(), |h| h.1.clone());
                        let mut arrivals: Vec<&String> = if std::sync::Arc::ptr_eq(&p.ids, &old.ids) { vec![] } else { p.ids.iter().filter(|id| !old.index.contains_key(*id)).collect() };
                        // a list that fills up is simply there; what is built, or a few rows more, comes in softly
                        if arrivals.len() > 120 && arrivals.iter().filter(|id| !nodes.contains_key(**id)).count() > 120 {
                            arrivals.retain(|id| nodes.contains_key(*id));
                        }
                        let gap = (0.7 / arrivals.len().max(1) as f64).min(0.065);
                        let animate=!self.reduced_motion();
                        for (i, id) in arrivals.into_iter().filter(|_|animate).enumerate() {
                            self.fresh.insert(format!("{}/{id}", self.space), (now + Duration::from_secs_f64(gap * i as f64), author.clone()));
                        }
                        if let Some(at) = changed.first().filter(|_| self.edit_mode).and_then(|id| p.centre_of(id)) {
                            self.ripples.push((Point::new(at.0, at.1), now));
                        }
                        if self.edit_mode && changed.len() <= 60 {
                            self.pulses.extend(changed.into_iter().map(|id| (id, now, who)));
                        }
                    }
                }
                self.cmds = commands_for(&self.world, &self.space, &p, self.time(), &self.fonts, 2, self.settle());
                if self.light {soften(&mut self.cmds,1.);}
                self.proj = Some(p);
            }
            Err(e) => self.say(format!("{}: {}", e.code, e.message)),
        }
    }

    fn refresh_side_tables(&mut self) {
        self.last_side = Instant::now();
        self.staff = self.store.staff_in(&self.world);
        let stamp = self.store.picture_stamp().unwrap_or_default();
        if stamp != self.pics_stamp {
            self.pics_stamp = stamp;
            let drawn = starters::pictures().filter_map(|(n, b)| Some((n, medium_render::decode_png(b)?)));
            self.pics = drawn.chain(self.store.picture_bytes().unwrap_or_default().into_iter().filter_map(|(n, b)| Some((n, medium_render::decode_png(&b)?)))).filter_map(|(n, p)| {
                let data = vello::peniko::ImageData { data: vello::peniko::Blob::new(p.rgba.clone()), format: vello::peniko::ImageFormat::Rgba8, alpha_type: vello::peniko::ImageAlphaType::Alpha, width: p.w, height: p.h };
                Some((n, (p.w, p.h, data)))
            }).collect();
        }
        self.history = self.store.history(28).unwrap_or_default();
        self.stream = self.store.activity(60);
        let signals = self.store.signals(true);
        self.suggestions = signals.iter().filter(|c| c.verb == "suggest").cloned().collect();
        self.claims = signals.into_iter().filter(|c| c.verb == "claim").collect();
        self.record_notice = self.store.has_record_reviews();
        self.proposals = self.store.proposals("pending").unwrap_or_default();
        let pending = medium_store::work::pending(&self.store, &self.world);
        self.asking_workers = pending.iter().filter(|p| p.2.is_none()).map(|(wr, c, _)| {
            let what = match c.mode.as_str() {
                "build" => format!("build the space “{}”", c.target),
                "folder" if c.folder.is_empty() => "work on files (no folder chosen yet)".to_string(),
                "folder" => format!("read, edit and run commands in {}", c.folder.replace(&std::env::var("HOME").unwrap_or_default(), "~")),
                _ => "answer there".to_string(),
            };
            let who = wr.node["label"].as_str().filter(|l| !l.is_empty()).map_or_else(|| wr.id.trim_start_matches("ai_").replace('_', " "), str::to_string);
            let app = self.world.space("origin").ok().and_then(|n| n.get(&format!("{}_name", wr.space))).and_then(|t| t["text"].as_str()).map_or_else(|| wr.space.replace('_', " "), str::to_string);
            let harness = match c.harness.as_str() { "claude" => "Claude", "codex" => "Codex", other => other };
            (wr.space.clone(), wr.id.clone(), format!("{who} in {app} wants to use {harness} to {what}"))
        }).collect();
        // the application shows that it waits for the person, not that it is queued
        for (wr, _, decided) in &pending {
            if decided.is_none() && wr.status != "waiting" {
                self.store.set_live(&wr.space, &format!("{}.status", wr.id), &json!("waiting"));
            }
        }
        if pending.iter().any(|p| p.2 == Some(true)) {
            start_runner();
        }
        self.build_feed.clear();
        for job in &mut self.jobs{
            if let Some(id)=job.report.as_ref().and_then(result::ask_id){
                job.id=id;
                self.build_feed.extend(self.store.build_steps(id));
            }
        }
        let mut live=std::collections::HashSet::new();
        for p in self.store.presence(45.0).unwrap_or_default() {
            if p.author == HUMAN || p.author == "engine" {
                continue;
            }
            if self.build_feed.iter().any(|s|s.space==p.space && s.author==p.author){continue}
            live.insert(p.author.clone());
            let c=self.cursors.entry(p.author.clone()).or_insert_with(|| Cursor::new(p.clone()));
            let switched=c.presence.space!=p.space;
            c.presence=p;
            if switched || !c.section.is_empty(){c.section.clear();c.focus=None;c.reset();}
        }
        for step in &self.build_feed{
            if step.status=="active" && step.anchor!="phase" && step.space==self.space{live.insert(step.author.clone());}
        }
        self.cursors.retain(|k, _| live.contains(k));
        self.sync_build_cursors();
        // once the work this window started has finished, its builders' cursors leave with it
        if self.jobs.is_empty() {
            self.cursors.retain(|_, c| c.presence.age_seconds < 10.0);
        }
    }

    /// Looks at the world file; reloads when another client (or we) changed it.
    fn poll(&mut self) -> bool {
        self.last_poll = Instant::now();
        let v = self.store.data_version();
        let head = self.store.head().unwrap_or(self.rev);
        if v == self.data_version && head == self.rev {
            return false;
        }
        self.data_version = v;
        self.refresh_decisions();
        let stamp = self.store.live_stamp();
        let cursor=self.store.record_cursor().unwrap_or(-1);
        let records_changed=cursor!=self.record_cursor;
        self.record_cursor=cursor;
        if records_changed { self.refresh_company_priority(); }
        if head == self.rev && (stamp != self.live_stamp || records_changed) {
            self.live_stamp = stamp;
            if let Ok((_, mut world)) = self.store.read_live() {
                if self.light {
                    lighten(&mut world);
                }
                self.world = world;
                self.rebuild(false);
            }
        }
        if head != self.rev {
            self.live_stamp = stamp;
            if let Ok((rev, mut world)) = self.store.read_live() {
                if self.light {
                    lighten(&mut world);
                }
                // every literal number that changed on an entity that was already here starts a short transition
                if let (Ok(old), Ok(new)) = (self.world.space(&self.space), world.space(&self.space)) {
                    let now = Instant::now();
                    let mut starts = vec![];
                    for (id, node) in new {
                        let Some(before) = old.get(id) else { continue };
                        for (k, v) in node.as_object().into_iter().flatten() {
                            if let (Some(a), Some(b)) = (before.get(k).filter(|x| x.is_number()).and_then(J::as_f64), v.as_f64().filter(|_| v.is_number())) {
                                if a != b && (k != "value" || node["kind"] != "state" || rolls(new, id)) {
                                    starts.push((id.clone(), k.clone(), a, b, now));
                                }
                            }
                        }
                    }
                    if starts.len() <= 200 {
                        self.tweens.retain(|t| !starts.iter().any(|s| s.0 == t.0 && s.1 == t.1));
                        self.tweens.extend(starts);
                    }
                }
                // a request made from the Observatory: go to the space it creates, to watch it being built
                if let Some((before, when)) = &self.spaces_at_ask {
                    if self.space == "origin" && when.elapsed() < Duration::from_secs(120) {
                        let new = world.spaces.keys().find(|k| !before.contains(k) && !k.ends_with("_out")).cloned();
                        if let Some(new) = new {
                            self.spaces_at_ask = None;
                            self.rev = rev;
                            self.world = world;
                            self.refresh_side_tables();
                            self.enter(new, None);
                            return true;
                        }
                    }
                }
                self.rev = rev;
                self.world = world;
                if !self.world.spaces.contains_key(&self.space) {
                    self.space = "origin".into();
                    self.stack.clear();
                    self.proj = None;
                }
                let _ = self.store.refresh_opportunity(&self.world, &self.space, self.rev);
                self.refresh_side_tables();
                self.rebuild(true);
                return true;
            }
        }
        self.refresh_side_tables();
        true
    }

    fn commit(&mut self, ops: Vec<J>) {
        match self.store.commit(&json!({"base": self.rev, "author": HUMAN, "ops": ops})) {
            Ok(done) => {
                // a change that was only this person's own view writes no revision: read again all the same
                if done.revision == self.rev {
                    self.data_version = self.data_version.wrapping_sub(1);
                    self.live_stamp.0 = self.live_stamp.0.wrapping_sub(1);
                }
                self.poll();
            }
            Err(e) => self.say(format!("{} — {}", e.message, e.hint.unwrap_or_default())),
        }
    }

    // ---- geometry ----
    fn size(&self) -> (f64, f64) {
        #[cfg(test)]
        if let Some((w,h,_))=self.viewport{return (w,h)}
        self.gpu.as_ref().map_or((1280.0, 800.0), |g| (g.surface.config.width as f64, g.surface.config.height as f64))
    }
    /// The space shown lays itself out to the window (an app or the home screen), so the camera stays put.
    fn fills_window(&self) -> bool {
        !self.edit_mode && self.tween.is_none() && self.proj.as_ref().is_some_and(|p| p.uses_window)
    }
    /// The scale the dock and the window's other chrome are drawn at: the screen's, less in a small window.
    fn chrome(&self) -> f64 {
        let (w, h) = self.size();
        self.dpi().min(w / 560.0).min(h / 580.0)
    }
    /// The home screen as the person uses it: the page fills the window and holds its own prompt.
    fn at_ease(&self) -> bool {
        self.space == "origin" && !self.edit_mode
    }
    /// How open the dock should be: open while something is being typed, otherwise as the person left it.
    /// On the home screen the prompt in the page is the open dock, so the floating one stays folded.
    fn dock_goal(&self) -> f64 {
        let in_page = self.at_ease() && self.world.space("origin").is_ok_and(|n| n.contains_key("ask_box"));
        if self.asking.is_some() || (self.dock_open && !in_page) { 1.0 } else { 0.0 }
    }
    /// Draw again in so many milliseconds, unless something asks for it sooner.
    fn soon(&self, ms: u64) {
        let at = Instant::now() + Duration::from_millis(ms);
        if self.again.get().is_none_or(|t| at < t) {
            self.again.set(Some(at));
        }
    }
    /// Moves the dock toward open or folded; with no time passed it is there at once. True while it moves.
    fn step_dock(&mut self, dt: f64) -> bool {
        let goal = self.dock_goal();
        if dt <= 0.0 || self.reduced_motion() || (goal - self.dock_t).abs() < 0.004 {
            let moved = self.dock_t != goal;
            self.dock_t = goal;
            return moved;
        }
        self.dock_t += (goal - self.dock_t) * (1.0 - (-dt * 13.0).exp());
        true
    }
    /// The floating dock's height now, in pixels, without the lines a long request adds (those are `dock_grown`).
    fn dock_height(&self) -> f64 {
        let e = self.dock_t * self.dock_t * (3.0 - 2.0 * self.dock_t);
        (DOCK_FOLDED + (DOCK_OPEN - DOCK_FOLDED) * e) * self.chrome()
    }
    /// The room kept under an application for the dock and a running request's line. The home page runs to
    /// the bottom of the window, and the dock floats over it.
    fn ribbon(&self)->f64 {
        if self.at_ease() { return 0.0 }
        let jobs = if self.jobs.is_empty() { 0.0 } else { JOB_ROW * self.chrome() };
        (DOCK_INSET + 8.0) * self.chrome() + self.dock_height() + self.dock_grown + jobs
    }
    /// The room kept above an application for the kitsune and Settings.
    fn crown(&self) -> f64 {
        // a worker's question has a row of its own, so it never lies over what the person is reading
        let asks = if self.asking_workers.is_empty() { 0.0 } else { ASK_ROW * self.chrome() };
        asks + if self.at_ease() { 0.0 } else { CROWN * self.chrome() }
    }
    fn dpi(&self) -> f64 {
        #[cfg(test)]
        if let Some((_,_,d))=self.viewport{return d}
        self.window.as_ref().map_or(1.0, |w| w.scale_factor())
    }
    /// The room a space that fills the window has, in space units, and the scale it is shown at: one unit to
    /// one point, shrunk only when the window is smaller than the standard frame.
    fn room(&self) -> ((f64, f64), f64) {
        let (w, h) = self.size();
        let d = self.dpi();
        let edge = if self.at_ease() { 20.0 } else { 6.0 };
        let (aw, ah) = ((w - 24.0 * d).max(100.0), (h - self.ribbon() - self.crown() - edge * d).max(100.0));
        let k = d.min(aw / FRAME.0).min(ah / FRAME.1);
        ((aw / k, ah / k), k)
    }
    /// What only this window knows, for expressions that ask: its size, the pointer, the keyboard.
    fn ambient(&self) -> Ambient {
        let pressed = self.down.as_ref().filter(|d| !d.moved).and_then(|d| d.entity.clone());
        Ambient { window: [self.room().0 .0, self.room().0 .1], hover: self.hover.clone(), pressed, focus: self.editing.as_ref().map(|e| e.0.clone()) }
    }
    fn fit(&self) -> Affine {
        let (w, h) = self.size();
        let (ribbon, crown) = (self.ribbon(), self.crown());
        let tall = h - ribbon - crown;
        if self.proj.as_ref().is_some_and(|p| p.uses_window) {
            let ((sw, sh), k) = self.room();
            return Affine::translate(((w - sw * k) / 2.0, crown + (tall - sh * k) / 2.0)) * Affine::scale(k);
        }
        let k = (w / FRAME.0).min(tall / FRAME.1) * 0.94;
        Affine::translate(((w - FRAME.0 * k) / 2.0, crown + (tall - FRAME.1 * k) / 2.0)) * Affine::scale(k)
    }
    fn view_of(&self, c: Camera) -> Affine {
        self.fit() * Affine::translate((c.x, c.y)) * Affine::scale(c.scale)
    }
    fn view(&self) -> Affine {
        self.view_of(self.cam)
    }
    fn to_space(&self, screen: Point) -> Point {
        self.view().inverse() * screen
    }
    fn entity_at(&self, screen: Point) -> Option<String> {
        let slop = 3.0 / (self.view().as_coeffs()[0]).max(1e-6);
        hit(&self.cmds, self.to_space(screen), slop).and_then(|s| s.split_once('/')).map(|(_, id)| id.to_string())
    }
    /// An entity as projected: a copy made by a repeated group, or the stored entity.
    fn node(&self, id: &str) -> Option<J> {
        self.proj.as_ref().and_then(|p| p.node(id)).or_else(|| self.world.space(&self.space).ok()?.get(id).cloned())
    }
    /// Scrolls the scrolling group under the pointer, if there is one with room to move. False otherwise,
    /// so the wheel pans the canvas as before.
    fn scroll_at(&mut self, screen: Point, dy: f64, notched: bool) -> bool {
        if !self.book.open && !self.files.preview && self.prompt.max_scroll()>0. && self.menu.is_none() &&
            self.presses.iter().rev().find(|(r,_)|r.contains(screen)).is_some_and(|(_,p)|matches!(p,Press::Ask) && self.prompt.area.inflate(24.*self.dpi(),12.*self.dpi()).contains(screen)){
            self.prompt.scroll(dy);
            return true
        }
        let Some(p) = &self.proj else { return false };
        let mut g = match self.entity_at(screen).and_then(|id| p.index.get(&id).copied()) {
            Some(e) if p.field(e, "scroll").is_some_and(medium_kernel::Value::truthy) => Some(e),
            Some(e) => p.scroller(e),
            // over nothing, such as a page's margins: the page around the point
            None => {
                let at = self.to_space(screen);
                p.scroller_at(at.x, at.y)
            }
        };
        // the nearest scrolling region with room to move: a list that fits passes the wheel on to the page
        let (g, room) = loop {
            let Some(at) = g else { return false };
            let (.., h) = p.geom(at);
            let room = (p.content_height(at) - h).max(0.0);
            if room > 0.0 {
                break (at, room);
            }
            g = p.scroller(at);
        };
        let k = self.view().as_coeffs()[0].max(1e-6);
        let key = format!("{}/{}", self.space, p.ids[g]);
        let shown = self.scrolls.get(&key).copied().unwrap_or_else(|| p.offsets.get(&g).copied().unwrap_or(0.0));
        let goal = self.glide.get(&key).copied().unwrap_or(shown);
        let next = (goal - dy / k).clamp(0.0, room);
        if !notched || std::env::var_os("MEDIUM_VIEW_FRAMES").is_some() || self.reduced_motion() {
            // a trackpad already glides, so the page stays under the fingers; smoothing it again only made it trail.
            // (A scripted window, or a person who asked for less motion, scrolls at once too.)
            self.glide.remove(&key);
            self.scrolls.insert(key, next);
            self.hover_dirty = true;
        } else {
            self.scrolls.entry(key.clone()).or_insert(shown);
            self.glide.insert(key, next);
        }
        true
    }
    /// Whether the person asked the system for less motion (macOS: Accessibility, Display, Reduce motion).
    fn reduced_motion(&self) -> bool {
        static REDUCED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *REDUCED.get_or_init(|| {
            std::process::Command::new("defaults").args(["read", "com.apple.universalaccess", "reduceMotion"]).output().is_ok_and(|o| String::from_utf8_lossy(&o.stdout).trim() == "1")
        })
    }
    fn zoom_about(&mut self, screen: Point, factor: f64) {
        let before = self.to_space(screen);
        self.cam.scale = (self.cam.scale * factor).clamp(0.05, 400.0);
        let after = self.to_space(screen);
        self.cam.x += (after.x - before.x) * self.cam.scale;
        self.cam.y += (after.y - before.y) * self.cam.scale;
    }

    // ---- navigation ----
    fn enter(&mut self, space: String, from: Option<[f64; 4]>) {
        if !self.world.spaces.contains_key(&space) {
            return;
        }
        match from {
            Some(b) => {
                // zoom until the portal's miniature fills the frame, then swap: the swap is invisible
                let (w, h) = (b[2] - b[0], b[3] - b[1]);
                let k = (w / FRAME.0).min(h / FRAME.1).max(1e-6);
                let (ix, iy) = (b[0] + (w - FRAME.0 * k) / 2.0, b[1] + (h - FRAME.1 * k) / 2.0);
                self.tween = Some(Tween { from: self.cam, to: Camera { scale: 1.0 / k, x: -ix / k, y: -iy / k }, start: Instant::now(), enter: Some(space) });
            }
            None => self.arrive(space),
        }
    }
    fn arrive(&mut self, space: String) {
        if space == "origin" {
            self.stack.clear();
        } else if self.stack.last() == Some(&space) {
            self.stack.pop();
        } else {
            self.stack.push(self.space.clone());
        }
        self.password_draft=None; self.private_input=None;
        if self.space!=space{
            self.leave_table();
            self.book.open=false;
        }
        self.space = space;
        if self.space != "origin" {
            let _ = self.store.refresh_opportunity(&self.world, &self.space, self.rev);
            self.suggestions = self.store.signals(true).into_iter().filter(|s| s.verb == "suggest").collect();
        }
        self.tweens.clear();
        self.arrived = Instant::now();
        self.fresh.clear();
        self.cam = HOME;
        self.proj = None;
        self.hover = None;
        self.inspect = None;
        self.editing = None;
        self.pulses.clear();
        for c in self.cursors.values_mut() {
            c.reset();
        }
        self.rebuild(false);
    }
    fn leave(&mut self) {
        let Some(parent) = self.stack.last().cloned() else {
            if self.cam != HOME {
                self.tween = Some(Tween { from: self.cam, to: HOME, start: Instant::now(), enter: None });
            }
            return;
        };
        let child = self.space.clone();
        self.arrive(parent);
        // start zoomed into the portal we came out of, and pull back
        if let Some(p) = &self.proj {
            if let Some(b) = (0..p.ids.len()).find(|&e| p.kind(e) == "portal" && p.text(e, "space").as_deref() == Some(child.as_str())).and_then(|e| p.bounds(e)) {
                let (w, h) = (b[2] - b[0], b[3] - b[1]);
                let k = (w / FRAME.0).min(h / FRAME.1).max(1e-6);
                let (ix, iy) = (b[0] + (w - FRAME.0 * k) / 2.0, b[1] + (h - FRAME.1 * k) / 2.0);
                self.cam = Camera { scale: 1.0 / k, x: -ix / k, y: -iy / k };
                self.tween = Some(Tween { from: self.cam, to: HOME, start: Instant::now(), enter: None });
            }
        }
    }

    // ---- input ----
    /// One step back: the revision before this one becomes current, as a new revision.
    fn undo(&mut self) {
        if self.rev > 0 {
            // a quick edit taken back at once was not what the person meant: it is no example
            if self.quick_rev.take() == Some(self.rev) {
                if let Ok(t) = std::fs::read_to_string(quick_file()) {
                    let kept: Vec<&str> = t.lines().collect();
                    let _ = std::fs::write(quick_file(), kept[..kept.len().saturating_sub(1)].iter().map(|l| format!("{l}\n")).collect::<String>());
                }
            }
            let rev = self.rev - 1;
            self.commit(vec![json!({"op": "restore", "revision": rev})]);
            self.say("Undone.");
        }
    }
    fn toggle_edit(&mut self) {
        self.edit_mode = !self.edit_mode;
        if !self.edit_mode {
            self.inspect = None;
            self.pulses.clear();
            self.ripples.clear();
        }
        self.hover_dirty = true;
        self.say(if self.edit_mode { "Edit mode: click a part to select it and say what it should do." } else { "Edit mode off." });
    }
    /// A click or a key during the opening screen ends it early, and does nothing else.
    fn skip_splash(&mut self) -> bool {
        match self.splash {
            Some(t) if t.elapsed().as_secs_f64() < SPLASH_HOLD => {
                self.splash = Some(Instant::now() - Duration::from_secs_f64(SPLASH_HOLD));
                self.redraw();
                true
            }
            _ => false,
        }
    }
    /// Opens the card to type in, with what was being typed when the dock was folded.
    fn open_ask(&mut self) {
        if self.asking.is_none() {
            self.asking = Some(self.draft.take().unwrap_or_default());
            self.caret = usize::MAX;
        }
    }
    /// Folds the dock down to its tabs, keeping what was typed, or opens it again. The choice is kept
    /// beside the world, so the window opens the same way next time.
    fn fold(&mut self) {
        if self.dock_goal() > 0.5 {
            if let Some(t) = self.asking.take().filter(|t| !t.trim().is_empty()) {
                self.draft = Some(t);
            }
            self.prompt = prompt::Prompt::default();
            self.sel_all = false;
            self.dock_open = false;
        } else {
            self.dock_open = true;
            self.open_ask();
        }
        let flag = db_path().with_extension("folded");
        let _ = if self.dock_open { std::fs::remove_file(&flag) } else { std::fs::write(&flag, "on") };
    }
    fn click(&mut self, at: Point, inspect: bool) {
        self.stirred = Instant::now();
        if self.skip_splash() {
            return;
        }
        let typing_in_card = self.sug_focus.take();
        let menu = self.menu.take();
        self.menu_at = None;
        // with a menu open, a click anywhere else only closes it: nothing underneath is pressed by accident
        if menu.is_some() {
            let inside = self.menu_panel.is_some_and(|p| p.contains(at));
            match self.presses.iter().rev().find(|(r, _)| r.contains(at)).map(|(_, p)| p.clone()) {
                Some(Press::Nothing) if inside => {
                    self.menu = menu;
                    self.sug_focus = typing_in_card;
                    return;
                }
                Some(_) if inside => {}
                Some(Press::Agent | Press::Plus | Press::Settings) => {}
                _ => {
                    self.sug_focus = typing_in_card;
                    return;
                }
            }
        }
        // the activity and staff panels close on a click anywhere else, and that click does nothing more
        if (self.drawer || self.team) && !self.side.iter().any(|r| r.contains(at)) && !menu.is_some_and(|_| self.menu_panel.is_some_and(|p| p.contains(at))) {
            self.drawer = false;
            self.team = false;
            self.sug_focus = typing_in_card;
            return;
        }
        let pressed = self.presses.iter().rev().find(|(r, _)| r.contains(at)).cloned();
        // a click away from the dock stops the typing there; what was typed stays in the card
        if pressed.is_none() && self.asking.is_some() && !self.book.open && self.desk.is_none() {
            let typed = self.asking.take().filter(|t| !t.trim().is_empty());
            if typed.is_some() {
                self.draft = typed;
            }
            self.sel_all = false;
            if self.space != "origin" {
                return;
            }
        }
        if let Some((_, press)) = pressed {
            // a click on the card itself keeps the keyboard where it was
            if matches!(press, Press::Nothing) {
                self.sug_focus = typing_in_card;
            }
            match press {
                Press::Company(action) => self.company_action(action),
                Press::Accept(id) | Press::Reject(id) => {
                    let accept = matches!(press, Press::Accept(_));
                    match self.store.decide(id, accept) {
                        Ok(_) => self.say(if accept { "Accepted." } else { "Rejected." }),
                        Err(e) => self.say(e.message),
                    }
                    self.poll();
                    self.refresh_side_tables();
                }
                Press::Settings => self.menu = (menu != Some("settings")).then_some("settings"),
                Press::Fold => self.fold(),
                Press::Onboard => self.onboard = true,
                Press::Ask => {
                    self.open_ask();
                    self.prompt.click(at,&self.fonts);
                    self.sel_all=false;
                }
                Press::Send => {
                    self.sel_all = false;
                    self.submit_ask();
                }
                Press::SuggestNext | Press::SuggestPrev => {
                    let n = self.suggestions.iter().filter(|s| s.space == self.space).count().max(1);
                    self.sug_at = (self.sug_at % n + if matches!(press, Press::SuggestNext) { 1 } else { n - 1 }) % n;
                }
                Press::SuggestChoose(id, name) => {
                    if let Some(f) = choose_files("Choose a file", false).into_iter().next() {
                        self.sug_vals.insert((id, name), f.to_string_lossy().to_string());
                    }
                }
                Press::Plus => {
                    self.open_ask();
                    self.menu = (menu != Some("plus")).then_some("plus");
                }
                Press::PlusDo(what) => match what {
                    "files" => {
                        for f in choose_files("Attach files", true) {
                            self.attach(f);
                        }
                    }
                    "open" => {
                        if let Some(f) = choose_files("Open a file as an app", false).into_iter().next() {
                            self.stage_file(f);
                            self.files.preview=true;
                        }
                    }
                    _ => self.clear_files(),
                },
                Press::PickAgent(choice) => {
                    match &choice {
                        Some(a) => medium_store::extra::choose_agent(a),
                        None => medium_store::extra::forget_agent(),
                    }
                    self.preferred=choice.clone();
                    self.agent = choice;
                }
                Press::SuggestField(id, name) => self.sug_focus = Some((id, name)),
                Press::PillToggle => self.pill_open = !self.pill_open,
                Press::SuggestOpen => self.sug_open = Some(self.space.clone()),
                Press::Suggest(id, _) if self.suggestions.iter().any(|s| s.id == id &&
                    s.shape.as_ref().is_some_and(|v| v.get("local_rule").is_some())) => {
                    match self.store.preview_opportunity(id, &self.space, self.rev) {
                        Ok(_) => self.say("Review the change before applying it."),
                        Err(e) => self.say(e.message),
                    }
                    self.refresh_side_tables();
                }
                Press::Suggest(id, ask) => {
                    let ask = self.with_entries(id, ask);
                    self.store.close_suggestion(id, "taken");
                    self.taken = Some(id);
                    self.refresh_side_tables();
                    self.start_ask(ask);
                }
                Press::SuggestOther(id) => {
                    let text = self.suggestions.iter().find(|s| s.id == id).and_then(|s| s.shape.as_ref()).and_then(|b| b["text"].as_str().map(str::to_string)).unwrap_or_default();
                    self.about = Some((id, text));
                    self.asking = Some(String::new());
                }
                Press::SuggestSkip(id) => {
                    self.store.close_suggestion(id, "dismissed");
                    self.refresh_side_tables();
                }
                Press::DeleteApp(space) => self.deleting = Some(space),
                Press::ShareApp(space) => {
                    self.sharing = Some(space);
                    self.share_said = None;
                }
                Press::ShareClose => self.sharing = None,
                Press::Team => self.team = !self.team,
                Press::Theme => {
                    // the choice is kept beside the world, so the window opens the same way next time
                    self.light = !self.light;
                    let flag = db_path().with_extension("dark");
                    let _ = if self.light { std::fs::remove_file(&flag) } else { std::fs::write(&flag, "on") };
                    if let Ok((_, mut world)) = self.store.read_live() {
                        if self.light {
                            lighten(&mut world);
                        }
                        self.world = world;
                        self.rebuild(false);
                    }
                }
                Press::KeepWorking => {
                    let flag = db_path().with_extension("keep");
                    if flag.exists() {
                        let _ = std::fs::remove_file(&flag);
                        self.say("Staff now work only while this window is open.");
                    } else {
                        let _ = std::fs::write(&flag, "on");
                        self.say("Staff will keep working after you close this window. Turn this off here to stop them.");
                    }
                }
                Press::ShareDo(what) => {
                    let Some(space) = self.sharing.clone() else { return };
                    let downloads = std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Downloads")).filter(|d| d.is_dir()).unwrap_or_else(std::env::temp_dir);
                    let me = medium_store::extra::home().join("medium");
                    match what {
                        "github" if self.share_job.is_none() => {
                            match std::process::Command::new(&me).args(["publish", &space]).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped()).spawn() {
                                Ok(child) => {
                                    self.share_job = Some((space, child, Instant::now()));
                                    self.share_said = None;
                                }
                                Err(e) => self.share_said = Some(format!("Could not start: {e}")),
                            }
                        }
                        "link" => {
                            if let Some(url) = published_url(&space) {
                                clip_set(&url);
                                let _ = std::process::Command::new("open").arg(&url).spawn();
                                self.share_said = Some("Link copied, and opened in your browser.".into());
                            }
                        }
                        "file" => {
                            let file = downloads.join(format!("{space}.medium.json"));
                            self.share_said = Some(match self.store.app_file(&space).and_then(|doc| std::fs::write(&file, doc.to_string()).map_err(|e| medium_kernel::Reject::new("storage", e.to_string()))) {
                                Ok(()) => {
                                    let _ = std::process::Command::new("open").arg("-R").arg(&file).spawn();
                                    format!("Saved to Downloads. Anyone can drop it on their window to open it.")
                                }
                                Err(e) => format!("Could not save it: {}", e.message),
                            });
                        }
                        "picture" => {
                            let file = downloads.join(format!("{space}.png"));
                            let made = std::process::Command::new(&me).args(["see", &space, "--out"]).arg(&file).args(["--window", "1280", "800", "--width", "1600"]).output().is_ok_and(|o| o.status.success());
                            self.share_said = Some(if made {
                                // the picture itself on the clipboard, ready to paste into a message
                                let _ = std::process::Command::new("osascript").arg("-e").arg(format!("set the clipboard to (read (POSIX file \"{}\") as «class PNGf»)", file.display())).status();
                                "Picture copied, and saved to Downloads.".into()
                            } else {
                                "Could not make the picture.".into()
                            });
                        }
                        _ => {}
                    }
                }
                Press::DeleteNo => self.deleting = None,
                Press::DeleteYes(space) => {
                    self.deleting = None;
                    // the card on the home screen and the space itself go in one change, so Undo brings both back
                    let mut ops = vec![];
                    if self.world.space("origin").is_ok_and(|n| n.contains_key(&format!("{space}_card"))) {
                        ops.push(json!({"op": "delete", "space": "origin", "id": format!("{space}_card"), "tree": true}));
                    }
                    ops.push(json!({"op": "remove", "space": space}));
                    self.commit(ops);
                    self.say("Deleted. Undo brings it back.");
                }
                Press::File(action)=>self.file_action(action),
                Press::CloseSetup => self.onboard = false,
                Press::Choose(agent) => {
                    medium_store::extra::choose_agent(&agent);
                    self.agent = Some(agent);
                    self.onboard = false;
                }
                Press::Install(agent) => self.begin_setup(&agent, medium_store::extra::SetupStep::Install),
                Press::SignIn(agent) => self.begin_setup(&agent, medium_store::extra::SetupStep::SignIn),
                Press::SetupStop => {
                    self.setup = None;
                    self.setup_check = None;
                    self.setup_said = None;
                }
                Press::OpenPage(url) => {
                    // only ever a page the agent's own sign-in named
                    if url.starts_with("https://") {
                        if let Ok(mut c) = std::process::Command::new("/usr/bin/open").arg(&url).spawn() {
                            let _ = c.wait();
                        }
                    }
                }
                Press::CopyLink(url) => {
                    clip_set(&url);
                    self.say("Link copied.");
                }
                Press::Agent => {
                    self.open_ask();
                    self.menu = (menu != Some("agent")).then_some("agent");
                }
                Press::Undo => self.undo(),
                Press::Book(a)=>self.book_action(a),
                Press::Activity => self.drawer = !self.drawer,
                Press::Edit => self.toggle_edit(),
                Press::Worker(space, worker, allowed) => {
                    let wr = medium_store::work::workers(&self.world).into_iter().find(|w| w.space == space && w.id == worker);
                    if let Some(wr) = wr {
                        let c = medium_store::work::config(&self.world, &wr);
                        match self.store.decide_worker(&space, &worker, &c.harness, &c.mode, &c.target, allowed) {
                            Ok(()) => self.say(if allowed { format!("{worker} may use {}. It starts now.", c.harness) } else { format!("{worker} will not run.") }),
                            Err(e) => self.say(e.message),
                        }
                        // a runner settles both: it starts allowed work and marks a refused request as failed
                        start_runner_anyway();
                        self.refresh_side_tables();
                    }
                }
                Press::Go(space) => self.enter(space, None),
                Press::Nothing => {}
                Press::Stop(id) => {
                    if let Some(i) = self.jobs.iter().position(|j| j.child.id() as i64 == id) {
                        let j = self.jobs.remove(i);
                        // the whole crew: the request and every agent it started
                        let ask=j.report.as_ref().and_then(result::ask_id);
                        medium_store::scheduler::cancel_request(j.child);
                        if let Some(k)=ask{
                            let _=self.store.set_ask(k,"stopped",&j.agent);
                        }
                        self.store.record(&j.agent, "refused", &j.space, "stopped by the person");
                        self.say(format!("Stopped {}. What it had already built stays; use the history dots to step back.", j.agent));
                        self.refresh_side_tables();
                    }
                }
            }
            return;
        }
        self.armed = None;
        if !inspect {
            self.close_popovers(Some(self.to_space(at)));
        }
        let Some(id) = self.entity_at(at) else {
            self.inspect = None;
            self.leave_edit();
            return;
        };
        if inspect {
            self.edit_mode = true;
            self.inspect = Some(id);
            return;
        }
        // a part with the role "ask" (the home screen's prompt and its suggestions) opens the ask box, with
        // the part's label, if it has one, already typed in
        let mut up = Some(id.clone());
        for _ in 0..8 {
            let Some(n) = up.as_deref().and_then(|i| self.node(i)) else { break };
            if n["role"] == "ask" {
                self.asking = Some(n["label"].as_str().unwrap_or("").to_string());
                self.caret = usize::MAX;
                return;
            }
            up = n["in"].as_str().map(str::to_string);
        }
        // a click on a label inside a button belongs to the button: the nearest enclosing entity that does something
        let acts = |n: &J| n.get("action").is_some() || n.get("edit").is_some() || n["kind"] == "portal";
        let mut at_id = id.clone();
        let mut found = None;
        for _ in 0..8 {
            let Some(n) = self.node(&at_id) else { break };
            if acts(&n) {
                found = Some(at_id.clone());
                break;
            }
            match n["in"].as_str() {
                Some(g) => at_id = g.to_string(),
                None => break,
            }
        }
        // a click anywhere in an input box (a group holding one editable text) types into that text
        let found = found.or_else(|| {
            let p = self.proj.as_ref()?;
            let mut g = p.index.get(&id).copied();
            for _ in 0..3 {
                let at = g?;
                if let Some(one) = p.sole_edit(at).filter(|_| p.kind(at) == "group") {
                    return Some(p.ids[one].clone());
                }
                g = p.parent[at];
            }
            None
        });
        let id = found.unwrap_or(id);
        // a button that is also an input box (a search bar that opens its results when clicked): the click
        // does what the button does and then types into the one editable text it holds
        let typed = self.node(&id).filter(|n| n["kind"] == "group" && n.get("action").is_some()).and_then(|_| {
            let p = self.proj.as_ref()?;
            p.sole_edit(*p.index.get(&id)?).map(|one| p.ids[one].clone())
        });
        // pressing elsewhere while typing keeps what was typed
        if self.editing.as_ref().is_some_and(|e| e.0 != id && Some(&e.0) != typed.as_ref()) {
            self.leave_edit();
        }
        self.press(id);
        if let Some(t) = typed {
            self.press(t);
        }
    }

    /// Closes open popovers that `at` (in space coordinates) is outside of, and outside of their anchor, by
    /// setting the state their `show` reads to false. With no point, closes them all (Escape). True if any closed.
    /// The things that can be chosen in the menus that are open, in order.
    fn menu_items(&self) -> Vec<String> {
        let Some(p) = &self.proj else { return vec![] };
        (0..p.ids.len()).filter(|&e| p.acts(e) && !p.hidden(e) && !p.floats(e) && p.popover_of(e).is_some_and(|m| !p.hidden(m))).map(|e| p.ids[e].clone()).collect()
    }

    /// Arrow keys in an open menu: the next or previous item lights up as if pointed at. False when no menu is open.
    fn menu_step(&mut self, down: bool) -> bool {
        let items = self.menu_items();
        if items.is_empty() {
            return false;
        }
        let at = self.hover.as_ref().and_then(|h| items.iter().position(|i| i == h));
        let next = match (at, down) {
            (Some(i), true) => (i + 1) % items.len(),
            (Some(i), false) => (i + items.len() - 1) % items.len(),
            (None, true) => 0,
            (None, false) => items.len() - 1,
        };
        self.hover = Some(items[next].clone());
        self.rebuild(false);
        true
    }

    fn close_popovers(&mut self, at: Option<Point>) -> bool {
        let Some(p) = &self.proj else { return false };
        let Ok(nodes) = self.world.space(&self.space) else { return false };
        let inside = |e: usize| at.is_some_and(|pt| p.bounds(e).is_some_and(|b| pt.x >= b[0] && pt.x <= b[2] && pt.y >= b[1] && pt.y <= b[3]));
        let mut ops = vec![];
        for e in 0..p.ids.len() {
            if !p.floats(e) || p.hidden(e) || inside(e) {
                continue;
            }
            if p.text(e, "over").and_then(|a| p.index.get(&a).copied()).is_some_and(|a| inside(a)) {
                continue;
            }
            // something inside a popover that floats over this one counts as inside it
            if (0..p.ids.len()).any(|f| f != e && p.floats(f) && !p.hidden(f) && inside(f) && p.text(f, "over").and_then(|a| p.index.get(&a).copied()).and_then(|a| p.popover_of(a)) == Some(e)) {
                continue;
            }
            let stored = nodes.get(&p.ids[e]).cloned().or_else(|| p.node(&p.ids[e]));
            if let Some(J::Array(r)) = stored.as_ref().map(|n| &n["show"]) {
                if r.len() == 3 && r[0] == "@" && r[2] == "value" {
                    if let Some(state) = r[1].as_str() {
                        let off = match nodes.get(state).map(|n| &n["value"]) { Some(J::String(_)) => json!(""), Some(J::Number(_)) => json!(0), _ => json!(false) };
                        ops.push(json!({"op": "patch", "space": self.space, "id": state, "fields": {"value": off}}));
                    }
                }
            }
        }
        if ops.is_empty() {
            return false;
        }
        self.commit(ops);
        true
    }

    /// Does what pressing a part does: start typing into it, enter a portal, or run its action.
    fn press(&mut self, id: String) {
        if self.space=="origin" && (id.starts_with("kit_start_") || id.starts_with("kit_example_")) && self.open_starter(&id){return}
        let Some(node) = self.node(&id) else { return };
        if self.space=="origin" && id=="guided" {
            self.company_action(company::Action::Guide);
            return;
        }
        if self.space=="origin" && id=="sample" && node["action"]==json!(["go","northstar"]) {
            self.company_action(company::Action::Sample);
            return;
        }
        if id=="kit_connect" || id=="kit_work" {
            self.company_action(company::Action::Live(if id=="kit_connect"{"import"}else{"board"}));
            return
        }
        if id=="auth_btn" && self.node("auth_passt").is_some_and(|n| medium_kernel::private_field(&n)) {
            if self.private_edit(){self.finish_edit();}
            self.submit_login();
            return
        }
        if id=="auth_switch" || id=="nav_out"{self.password_draft=None;}
        if medium_kernel::private_field(&node){
            if !self.private_edit(){
                let target=node["edit"].as_str().unwrap_or_default();
                let text=self.password_draft.take().filter(|v|v.0==id && v.1==target).map(|v|v.2).unwrap_or_default();
                self.private_input=Some(id.clone());
                self.editing=Some((id,target.into(),text));
                self.sel_all=false;
                self.caret=usize::MAX;
                self.rebuild(false);
            }
            return
        }
        if node["edit"].is_array() {
            // an edit behaviour: the entity decides what the typed text does; start from what it shows now
            let shown = self.proj.as_ref().and_then(|p| p.get(&id, "text")).map(|v| v.text()).unwrap_or_default();
            if self.editing.as_ref().map(|e| &e.0) != Some(&id) {
                self.editing = Some((id, String::new(), shown));
                self.caret = usize::MAX;
                self.rebuild(false);
            }
        } else if let Some(target) = node["edit"].as_str() {
            let current = self.proj.as_ref().and_then(|p| p.get(target, "value")).map(|v| v.text()).unwrap_or_default();
            if self.editing.as_ref().map(|e| &e.0) != Some(&id) {
                self.editing = Some((id, target.to_string(), current));
                self.caret = usize::MAX;
                self.rebuild(false);
            }
        } else if node["kind"] == "portal" {
            let b = self.proj.as_ref().and_then(|p| p.index.get(&id).and_then(|&e| p.bounds(e)));
            self.enter(node["space"].as_str().unwrap_or("").to_string(), b);
        } else if let Some(a) = node.get("action") {
            if a[0] == "go" {
                // the copy's own action, where the pressed thing is a repeated row: its target may be computed
                let to = self.proj.as_ref().and_then(|p| { let e = *p.index.get(&id)?; p.destination(&p.action(e).filter(|x| x[0] == "go").unwrap_or_else(|| a.clone())[1], &self.world.library) }).filter(|s| self.world.spaces.contains_key(s));
                if let Some(to) = to {
                    self.enter(to, None);
                }
            } else if a[0] == "choose" {
                // the system's own picker; the chosen path goes into the state
                let what = if a[1] == "file" { "file" } else { "folder" };
                let target = a[2].as_str().unwrap_or("").to_string();
                let out = std::process::Command::new("osascript").args(["-e", &format!("POSIX path of (choose {what} with prompt \"Choose a {what}\")")]).output();
                match out {
                    Ok(o) if o.status.success() => {
                        let path = String::from_utf8_lossy(&o.stdout).trim().trim_end_matches('/').to_string();
                        let space = self.space.clone();
                        self.commit(vec![json!({"op": "patch", "space": space, "id": target, "fields": {"value": path}})]);
                    }
                    _ => self.say("Nothing chosen."),
                }
            } else {
                let space = self.space.clone();
                self.commit(vec![json!({"op": "activate", "space": space, "id": id})]);
            }
        } else if self.edit_mode {
            self.inspect = Some(id);
        }
    }

    /// While the pointer is down a drag is applied to this window's copy of the world only, so it
    /// is instant and writes nothing. Releasing commits the final position as a single revision.
    fn drag_entity(&mut self, id: &str, at: Point, release: bool) {
        let Some(p) = &self.proj else { return };
        let Some(&e) = p.index.get(id) else { return };
        let (s, ox, oy) = p.placement(e);
        let sp = self.to_space(at);
        let (ex, ey, ..) = p.geom(e);
        let local = [(sp.x - ox) / s - ex, (sp.y - oy) / s - ey];
        let op = json!({"op": "activate", "space": self.space, "id": id, "pointer": local});
        if release {
            self.commit(vec![op]);
        } else if let Ok((next, _)) = apply_batch(&self.world, &[op]) {
            self.world = next;
            self.rebuild(false);
        }
    }

    /// What the small model reads in the sentence being typed about the inspected part, as an edit the
    /// kernel has applied on a copy and checked. Worked out again only when the part, the words or the
    /// world changed.
    fn refresh_quick(&mut self, now: bool) {
        let (Some(id), false) = (self.inspect.clone(), self.intent.trim().is_empty()) else {
            self.quick = None;
            return;
        };
        if self.quick.as_ref().is_some_and(|(i, t, r, _)| *i == id && *t == self.intent && *r == self.rev) {
            return;
        }
        // while keys are still coming the last preview stays; a pause brings the new one
        if !now && self.intent_at.elapsed().as_secs_f64() < 0.16 {
            return;
        }
        let read = medium_quick::propose(&self.world, &self.space, &id, &self.intent, &self.fonts, &self.ambient());
        self.quick = Some((id, self.intent.clone(), self.rev, read));
    }

    /// Return in the inspector: a quick edit the kernel has checked is made at once, as the person's own
    /// change; anything else goes to an agent.
    fn submit_intent(&mut self, to_agent: bool) {
        self.refresh_quick(true);
        if let Some((id, text, _, Ok(q))) = self.quick.take().filter(|_| !to_agent) {
            match self.store.commit(&json!({"base": self.rev, "author": HUMAN, "note": format!("{id}: {} · \"{}\"", q.explain, text.chars().take(80).collect::<String>()), "ops": q.ops})) {
                Ok(_) => {
                    self.poll();
                    // what the person confirmed teaches the model the next time it is trained
                    use std::io::Write;
                    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(quick_file()) {
                        let _ = f.write_all(medium_quick::example_line(q.kind, &q.reading, &text).as_bytes());
                    }
                    self.quick_rev = Some(self.rev);
                    self.say(format!("{}. ⌘Z takes it back.", q.explain));
                    self.intent.clear();
                    if q.gone {
                        self.inspect = None;
                    }
                }
                Err(e) => self.say(format!("{} — {}", e.message, e.hint.unwrap_or_default())),
            }
            return;
        }
        let text = std::mem::take(&mut self.intent);
        let (Some(id), false) = (self.inspect.clone(), text.trim().is_empty()) else { return };
        use std::os::unix::process::CommandExt;
        let Some(agent) = medium_store::extra::which_agent() else {
            self.intent = text;
            self.onboard = true;
            return;
        };
        let me = medium_store::extra::home().join("medium");
        let log = db_path().parent().unwrap_or(std::path::Path::new(".")).join("intent-window.log");
        let mut cmd = std::process::Command::new(&me);
        cmd.args(["intend", &self.space, &id, &text]).env("MEDIUM_OWNER", std::process::id().to_string()).process_group(0).stdin(std::process::Stdio::null());
        if let Ok(f) = std::fs::File::create(&log) {
            if let Ok(f2) = f.try_clone() {
                cmd.stdout(f).stderr(f2);
            }
        }
        match cmd.spawn() {
            Ok(child) => {
                self.say(format!("{agent} is working out how {id} should {text}. You will see a proposal to accept or reject."));
                self.jobs.push(Job { links:vec![],report:None,source:String::new(),id: -1, agent, text: format!("{id}: {text}"), space: self.space.clone(), child, started: Instant::now() });
                self.inspect = None;
                self.refresh_side_tables();
            }
            Err(e) => self.say(format!("Could not start: {e}")),
        }
    }

    /// A suggestion's request with what the person typed into the card's own inputs. A secret is not put in
    /// the request: it is saved in a file only this user can read, beside the world, and the builder is told
    /// where it is.
    fn with_entries(&mut self, id: i64, ask: String) -> String {
        let fields: Vec<J> = self.suggestions.iter().find(|s| s.id == id).and_then(|s| s.shape.as_ref()).and_then(|b| b["fields"].as_array().cloned()).unwrap_or_default();
        let mut lines = vec![];
        for f in &fields {
            let (name, label) = (f["name"].as_str().unwrap_or(""), f["label"].as_str().unwrap_or(""));
            let Some(value) = self.sug_vals.remove(&(id, name.to_string())).map(|v|if f["secret"]==true{v}else{v.trim().to_string()}).filter(|v| !v.is_empty()) else { continue };
            if f["secret"].as_bool().unwrap_or(false) {
                use std::os::unix::fs::PermissionsExt;
                let dir = db_path().parent().unwrap_or(std::path::Path::new(".")).join("secrets");
                let file = dir.join(name);
                // the folder and the file are the person's alone; the builder is told the secret's name, not where it is
                let saved = std::fs::create_dir_all(&dir).and_then(|_| std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))).and_then(|_| std::fs::write(&file, &value)).and_then(|_| std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)));
                match saved {
                    Ok(()) => lines.push(format!("- {label}: kept on this machine as the secret named {name}. You do not need its value and must not look for it: register the connector with --secret {name} and its program reads it at run time from the file \"$MEDIUM_SECRETS/{name}\". Never print it, and never put it in the world, in a message or in a log.")),
                    Err(e) => self.say(format!("Could not save {label}: {e}")),
                }
            } else if medium_store::board::takes_file(f) && PathBuf::from(&value).is_file() {
                // a file goes with the request the way an attached one does: the engine reads it on this machine
                let path = PathBuf::from(&value);
                lines.push(format!("- {label}: the attached file {}", path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()));
                if !self.attached.contains(&path) {
                    self.attached.push(path);
                }
            } else {
                lines.push(format!("- {label}: {value}"));
            }
        }
        if lines.is_empty() { ask } else { format!("{ask}\n\nThe person filled in:\n{}", lines.join("\n")) }
    }

    fn insert_prompt(&mut self,raw:&str){
        let pasted=clipboard::normalized(raw,true);
        if pasted.is_empty(){return}
        let buf=self.asking.get_or_insert_with(String::new);
        if std::mem::take(&mut self.sel_all){buf.clear();}
        let byte=buf.char_indices().nth(self.prompt.caret).map_or(buf.len(), |(i,_)|i);
        self.prompt.caret=buf[..byte].chars().count()+pasted.chars().count();
        buf.insert_str(byte,&pasted);
        self.prompt.follow=true;
    }

    fn paste_prompt(&mut self){
        self.menu=None;
        let text=clip_get();
        if !text.is_empty(){self.insert_prompt(&text);}
        else if let Some(p)=clip_picture(){self.attach_picture(p);}
        else{self.say("Copy some text or a picture first.");}
    }

    /// What a key press does, wherever it comes from: the keyboard, or a scripted run of the window.
    /// An open menu of the window's own takes the arrows, Return and Escape: move through its rows, choose
    /// the lit one, close it. False when no menu is open or the key is not one of those.
    fn menu_key(&mut self, logical: &Key) -> bool {
        if self.menu.is_none() {
            return false;
        }
        match logical {
            Key::Named(NamedKey::ArrowDown | NamedKey::ArrowUp) => {
                let down = matches!(logical, Key::Named(NamedKey::ArrowDown));
                let can: Vec<usize> = self.menu_rows.iter().enumerate().filter(|(_, r)| r.1).map(|(i, _)| i).collect();
                if !can.is_empty() {
                    let at = self.menu_at.and_then(|m| can.iter().position(|&i| i == m));
                    let next = match (at, down) { (Some(i), true) => (i + 1) % can.len(), (Some(i), false) => (i + can.len() - 1) % can.len(), (None, true) => 0, (None, false) => can.len() - 1 };
                    self.menu_at = Some(can[next]);
                    // the keys lead now: a pointer resting on another row does not hold the light
                    self.mouse = Point::new(-1.0, -1.0);
                }
            }
            Key::Named(NamedKey::Enter) => match self.menu_at.and_then(|m| self.menu_rows.get(m)).filter(|r| r.1).map(|r| r.0.center()) {
                Some(at) => self.click(at, false),
                None => self.menu = None,
            },
            Key::Named(NamedKey::Escape) => {
                self.menu = None;
                self.menu_at = None;
            }
            _ => return false,
        }
        true
    }
    fn key_pressed(&mut self, logical: &Key, text: Option<&str>) {
        self.stirred = Instant::now();
        if self.skip_splash() {
            return;
        }
        if self.book.open{self.book_key(logical,text);self.redraw();return}
        if self.files.preview {
            match logical{
                Key::Named(NamedKey::Escape)=>self.files.preview=false,
                Key::Named(NamedKey::PageUp|NamedKey::ArrowLeft)=>self.turn_page(-1),
                Key::Named(NamedKey::PageDown|NamedKey::ArrowRight)=>self.turn_page(1),
                _=>{}
            }
            self.redraw();return
        }
        if self.desk.is_some() {
            if *logical==Key::Named(NamedKey::Escape) { self.company_action(company::Action::Close); }
            else if let Some(desk)=self.desk.as_mut(){desk.input(logical,text,self.mods);self.redraw();}
            return;
        }
        let cmd = self.mods.super_key() || self.mods.control_key();
        let alt = self.mods.alt_key();
        let shift = self.mods.shift_key();
        // the boxes the window draws itself type at their end
        let mut at_end = usize::MAX;
        if self.onboard {
            // the choice can wait: escape keeps the engine's own pick
            if *logical == Key::Named(NamedKey::Escape) {
                self.onboard = false;
            }
            self.redraw();
            return;
        }
        if let Some(at) = self.sug_focus.clone() {
            // typing into an input on a suggestion card; Tab goes to the card's next input
            match logical {
                Key::Named(NamedKey::Escape | NamedKey::Enter) => self.sug_focus = None,
                Key::Named(NamedKey::Tab) => {
                    let names: Vec<String> = self.suggestions.iter().find(|s| s.id == at.0).and_then(|s| s.shape.as_ref()).and_then(|b| b["fields"].as_array()).into_iter().flatten().filter_map(|f| f["name"].as_str().map(str::to_string)).collect();
                    let next = names.iter().position(|n| *n == at.1).and_then(|i| names.get(i + 1)).cloned();
                    self.sug_focus = next.map(|n| (at.0, n));
                }
                key=>{
                    let secret=self.suggestions.iter().find(|s|s.id==at.0).and_then(|s|s.shape.as_ref())
                        .and_then(|b|b["fields"].as_array()).is_some_and(|fields|fields.iter().any(|f|f["name"]==at.1 && f["secret"]==true));
                    let value=self.sug_vals.entry(at).or_default();
                    if secret {password::edit(value,&mut at_end,&mut self.sel_all,key,text,self.mods)}
                    else{edit_keys(value,&mut at_end,&mut self.sel_all,key,text,cmd,alt,false,false)}
                }
            }
            self.redraw();
            return;
        }
        // The home prompt accepts the first character without stealing input
        // from a field, confirmation dialog or the canvas editor.
        if self.asking.is_none() && self.editing.is_none()
            && !self.edit_mode && self.inspect.is_none() && self.sharing.is_none()
            && self.deleting.is_none() && !self.drawer && !self.team
            && matches!(logical,Key::Character(c) if (self.space=="origin" && !cmd && c!="/") || (cmd && c=="v" && self.jobs.is_empty())) {
            self.open_ask();
            self.sel_all=false;
        }
        if self.menu_key(logical) {
            self.redraw();
            return;
        }
        if self.asking.is_some() {
            match logical {
                Key::Named(NamedKey::Enter) if !shift => { self.sel_all = false; self.submit_ask() }
                Key::Character(c) if cmd && c=="v"=>self.paste_prompt(),
                Key::Named(NamedKey::Escape) => { self.sel_all = false; self.prompt=prompt::Prompt::default(); self.asking = None; self.draft = None; self.about = None; self.clear_files() }
                key => {
                    if let Some(a) = &mut self.asking {
                        if self.prompt.navigate(key,cmd){
                            self.sel_all=false;
                            self.prompt.follow=true;
                        }else{
                            let old=self.prompt.caret;
                            edit_keys(a,&mut self.prompt.caret,&mut self.sel_all,key,text,cmd,alt,shift,true);
                            if old!=self.prompt.caret {self.prompt.follow=true;}
                        }
                    }
                }
            }
        } else if self.editing.is_some() {
            match logical {
                Key::Named(NamedKey::Enter) if self.private_edit()=>{
                    self.sel_all=false;
                    let submit=self.private_input.as_deref()==Some("auth_passt") && self.node("auth_btn").is_some_and(|b|b["keys"]=="enter");
                    self.finish_edit();
                    if submit {self.press("auth_btn".into());}
                }
                Key::Named(NamedKey::Enter) if !shift => { self.sel_all = false; self.finish_edit() }
                Key::Named(NamedKey::Escape) => { self.sel_all = false; self.private_input=None; self.editing = None; self.rebuild(false) }
                Key::Named(NamedKey::Tab) => { self.sel_all = false; self.tab(shift) }
                key if self.private_edit()=>{
                    if let Some(e)=&mut self.editing {password::edit(&mut e.2,&mut self.caret,&mut self.sel_all,key,text,self.mods);}
                    self.last_key=Instant::now();
                    self.rebuild(false);
                }
                key if cmd && !matches!(key, Key::Character(c) if ["a", "c", "x", "v"].contains(&c.as_str())) && self.shortcut(key, cmd, shift, alt) => {}
                key => {
                    if let Some(e) = &mut self.editing {
                        edit_keys(&mut e.2, &mut self.caret, &mut self.sel_all, key, text, cmd, alt, shift, true);
                    }
                    self.last_key = Instant::now();
                    self.rebuild(false);
                }
            }
        } else if self.inspect.is_some() && !(cmd && matches!(logical, Key::Character(c) if c == "c" && self.intent.is_empty())) {
            // the inspector is open: typing says what the part should do
            match logical {
                Key::Named(NamedKey::Enter) => { self.sel_all = false; self.submit_intent(shift) }
                Key::Named(NamedKey::Escape) => { self.sel_all = false; self.intent.clear(); self.inspect = None }
                key => {
                    edit_keys(&mut self.intent, &mut at_end, &mut self.sel_all, key, text, cmd, alt, false, false);
                    self.intent_at = Instant::now();
                }
            }
        } else if self.shortcut(logical, cmd, shift, alt) {
            // the space's own shortcut comes before the window's
        } else if matches!(logical, Key::Named(NamedKey::Tab)) {
            self.tab(shift);
        } else if cmd && matches!(logical, Key::Character(c) if c == "c") {
            // copy the text under the pointer (or the one being inspected) out of the world
            let id = self.inspect.clone().or_else(|| self.hover.clone());
            let text = id.and_then(|id| self.proj.as_ref().and_then(|p| p.get(&id, "text")).map(|v| v.text())).unwrap_or_default();
            if !text.is_empty() {
                clip_set(&text);
                self.say("Copied.".to_string());
            }
        } else {
            match logical {
                Key::Named(NamedKey::Escape) => {
                    if self.inspect.take().is_none() && !self.close_popovers(None) {
                        self.leave();
                    }
                }
                Key::Character(c) if c == "z" && (self.mods.super_key() || self.mods.control_key()) => self.undo(),
                // an open menu takes the arrows and Return: move through its items, choose the lit one
                Key::Named(NamedKey::ArrowDown) if self.menu_step(true) => {}
                Key::Named(NamedKey::ArrowUp) if self.menu_step(false) => {}
                Key::Named(NamedKey::Enter) if self.hover.as_ref().is_some_and(|h| self.menu_items().contains(h)) => {
                    if let Some(id) = self.hover.clone() {
                        self.press(id);
                    }
                }
                Key::Character(c) if c == "/" => self.open_ask(),
                Key::Named(NamedKey::Enter) => self.open_ask(),
                Key::Character(c) if c == "f" => self.tween = Some(Tween { from: self.cam, to: HOME, start: Instant::now(), enter: None }),
                Key::Character(c) if c == "i" => {
                    self.edit_mode = true;
                    self.inspect = self.hover.clone();
                }
                Key::Character(c) if c == "e" => self.toggle_edit(),
                Key::Character(c) if c == "a" => self.drawer = !self.drawer,
                Key::Character(c) if c == "g" => {
                    // go to where the work is
                    if let Some(at) = self.stream.iter().rev().find(|r| r.2 != HUMAN && self.world.spaces.contains_key(r.4.as_str())).map(|r| r.4.clone()) {
                        if at != self.space {
                            self.enter(at, None);
                        }
                    }
                }
                Key::Character(c) if c == "y" || c == "n" => {
                    if let Some(p) = self.proposals.first().map(|p| p.id) {
                        let _ = self.store.decide(p, c == "y");
                        self.poll();
                        self.refresh_side_tables();
                    }
                }
                _ => {}
            }
        }
        self.redraw();
    }

    /// A picture given to the window: it is attached, and the box opens ready to rebuild what it shows.
    fn attach_picture(&mut self, path: PathBuf) {
        self.attach(path);
        match &mut self.asking {
            Some(a) if a.trim().is_empty() => *a = "Build this as a working app".to_string(),
            None => self.asking = Some("Build this as a working app".to_string()),
            _ => {}
        }
        self.caret = usize::MAX;
        self.say("Picture attached. Press Return to build what it shows, or say what to change first.");
    }

    fn dropped(&mut self, path: PathBuf) {
        self.file_over = false;
        if path.extension().is_some_and(|e|e.eq_ignore_ascii_case("csv")) && self.flow_file(&path){return}
        self.stage_file(path);
    }

    /// A scripted run of the real window, for checking it without hands: MEDIUM_VIEW_PLAY is a list of steps
    /// separated by `;`. `drop:FILE`, `tap:next|option:N|field:N|skip|other|pill|stop|send` (a control the
    /// window drew, by kind), `click:X,Y` (points), `type:TEXT`, `key:enter|escape|tab|down|up`, `wait:SECONDS`,
    /// `until:suggestion|idle|space` (at most four minutes), `shot:FILE.png`, `quit`. Each step goes through
    /// the same code a hand does. Returns true when the run asks to end.
    /// Whether the script is at a "rest": the window then draws only when it would for a person.
    fn resting(&self) -> bool {
        self.play.get(self.play_at).is_some_and(|s| s.starts_with("rest"))
    }

    fn play_step(&mut self) -> bool {
        let Some(step) = self.play.get(self.play_at).cloned() else { return false };
        let (verb, arg) = step.split_once(':').unwrap_or((step.as_str(), ""));
        let since = *self.play_since.get_or_insert_with(Instant::now);
        let d = self.dpi();
        match verb {
            "size" => {
                let v: Vec<f64> = arg.split(',').filter_map(|n| n.trim().parse().ok()).collect();
                if let (&[w, h], Some(win)) = (v.as_slice(), &self.window) {
                    let _ = win.request_inner_size(winit::dpi::LogicalSize::new(w, h));
                }
            }
            "wait" | "rest" => {
                if since.elapsed().as_secs_f64() < arg.parse::<f64>().unwrap_or(1.0) {
                    return false;
                }
            }
            "until" => {
                let met = match arg {
                    "suggestion" => self.jobs.is_empty() && self.suggestions.iter().any(|s| s.space == self.space),
                    "idle" => self.jobs.is_empty(),
                    "space" => self.space != "origin",
                    _ => true,
                };
                if !met && since.elapsed() < Duration::from_secs(240) {
                    return false;
                }
                eprintln!("play: until {arg}: {} after {:.1}s", if met { "met" } else { "GAVE UP" }, since.elapsed().as_secs_f64());
            }
            "drop" => self.dropped(PathBuf::from(arg)),
            // the wheel, in points, with the pointer at the middle of the window (negative scrolls down)
            "wheel" => {
                let (w, h) = self.size();
                self.mouse = Point::new(w / 2.0, h / 2.0);
                let dy = arg.parse::<f64>().unwrap_or(0.0) * d;
                if self.fills_window() {
                    self.scroll_at(self.mouse, dy, true);
                    self.cam = HOME;
                } else if !self.scroll_at(self.mouse, dy, true) {
                    let k = self.fit().as_coeffs()[0];
                    self.cam.y += dy / k;
                }
            }
            "tap" => {
                let (kind, nth) = arg.split_once(':').map_or((arg, 0), |(k, n)| (k, n.parse::<usize>().unwrap_or(0)));
                let found = self.presses.iter().filter(|(_, p)| match (kind, p) {
                    ("settings", Press::Settings) | ("fold", Press::Fold) | ("edit", Press::Edit) | ("ask", Press::Ask) | ("activity", Press::Activity) | ("company", Press::Company(_)) | ("files", Press::Book(_)) | ("undo", Press::Undo) | ("go", Press::Go(_)) | ("next", Press::SuggestNext) | ("prev", Press::SuggestPrev) | ("choose", Press::SuggestChoose(..)) | ("agent", Press::Agent) | ("plus", Press::Plus) | ("pick", Press::PickAgent(_)) | ("plusdo", Press::PlusDo(_)) | ("option", Press::Suggest(..)) | ("field", Press::SuggestField(..)) | ("skip", Press::SuggestSkip(_)) | ("other", Press::SuggestOther(_)) | ("team", Press::Team) | ("theme", Press::Theme) | ("keep", Press::KeepWorking) | ("share", Press::ShareApp(_)) | ("sharedo", Press::ShareDo(_)) | ("pill", Press::PillToggle) | ("suggestions", Press::SuggestOpen) | ("stop", Press::Stop(_)) | ("send", Press::Send) => true,
                    _ => false,
                }).nth(nth).map(|(r, _)| r.center());
                match found {
                    Some(at) => self.click(at, false),
                    None => eprintln!("play: NOTHING TO TAP for {arg}"),
                }
            }
            // moves the suggestion card as a drag by its top would
            "nudge" => {
                let xy: Vec<f64> = arg.split(',').filter_map(|n| n.trim().parse().ok()).collect();
                if let (2, Some((id, _))) = (xy.len(), self.sug_card) {
                    self.sug_moved = Some((id, xy[0] * d, xy[1] * d));
                }
            }
            "click" => {
                let xy: Vec<f64> = arg.split(',').filter_map(|n| n.trim().parse().ok()).collect();
                if xy.len() == 2 {
                    self.mouse = Point::new(xy[0] * d, xy[1] * d);
                    self.clicked = Some(Instant::now());
                    Clock::felt(true);
                    self.click(self.mouse, false);
                    Clock::worked();
                }
            }
            "type" => {
                for c in arg.chars() {
                    let t = c.to_string();
                    self.key_pressed(&Key::Character(t.as_str().into()), Some(&t));
                }
            }
            "key" => {
                let named = match arg {
                    "enter" => Some(NamedKey::Enter),
                    "escape" => Some(NamedKey::Escape),
                    "tab" => Some(NamedKey::Tab),
                    "down" => Some(NamedKey::ArrowDown),
                    "up" => Some(NamedKey::ArrowUp),
                    _ => None,
                };
                if let Some(k) = named {
                    self.key_pressed(&Key::Named(k), None);
                }
            }
            // types as a person does, a key at a time
            "write" => {
                let chars: Vec<char> = arg.chars().collect();
                let due = ((since.elapsed().as_secs_f64() / 0.038) as usize).min(chars.len());
                for c in &chars[self.play_typed.min(due)..due] {
                    let t = c.to_string();
                    self.key_pressed(&Key::Character(t.as_str().into()), Some(&t));
                }
                self.play_typed = due;
                if due < chars.len() {
                    self.redraw();
                    return false;
                }
                self.play_typed = 0;
            }
            // names the stretch of the script that follows, in the timing file
            "mark" => {
                use std::io::Write;
                if let Some(mut f) = std::env::var_os("MEDIUM_VIEW_TIMING").and_then(|p| std::fs::OpenOptions::new().create(true).append(true).open(p).ok()) {
                    let _ = writeln!(f, "# {arg}");
                }
            }
            // the pointer wanders over the window for so many seconds
            "sweep" => {
                let (t, long) = (since.elapsed().as_secs_f64(), arg.parse::<f64>().unwrap_or(2.0));
                let (w, h) = self.size();
                self.pointer_at(Point::new(w * (0.5 + 0.42 * (t * 2.1).sin()), h * (0.5 + 0.4 * (t * 1.3).cos())));
                if t < long {
                    return false;
                }
            }
            // presses at a point and drags sideways and back for three seconds: "drag:x,y,width"
            "drag" => {
                let v: Vec<f64> = arg.split(',').filter_map(|n| n.trim().parse().ok()).collect();
                let &[x, y, wide] = v.as_slice() else { self.play_at += 1; return false };
                let t = since.elapsed().as_secs_f64();
                let at = Point::new((x + wide * (0.5 - 0.5 * (t * 2.1).cos())) * d, y * d);
                if self.down.is_none() {
                    self.mouse = at;
                    self.pressed_at(at);
                }
                self.pointer_at(at);
                if t < 3.0 {
                    return false;
                }
                self.released_at(at);
            }
            // the pointer travels there (it is drawn into a film)
            "move" => {
                let xy: Vec<f64> = arg.split(',').filter_map(|n| n.trim().parse().ok()).collect();
                if xy.len() == 2 {
                    self.mouse = Point::new(xy[0] * d, xy[1] * d);
                    self.hover_dirty = true;
                }
            }
            "shot" => self.shot = Some(PathBuf::from(arg)),
            "quit" => {
                self.film = None;
                return true;
            }
            other => eprintln!("play: unknown step {other}"),
        }
        if verb != "until" {
            eprintln!("play: {step}");
        }
        self.play_at += 1;
        self.play_since = None;
        self.redraw();
        false
    }

    fn submit_ask(&mut self) {
        if !self.attached.is_empty(){
            if !self.files_ready(){return}
            if self.asking.as_deref().is_none_or(|t|t.trim().is_empty()){self.files.preview=true;return}
        }
        self.prompt=prompt::Prompt::default();
        let Some(text) = self.asking.take().filter(|t| !t.trim().is_empty()) else { return };
        // an answer to a suggestion carries what was suggested, so the builder knows what it is about
        let text = match self.about.take() {
            Some((id, about)) => {
                self.store.close_suggestion(id, "taken");
                self.taken = Some(id);
                format!("{text}\n\n(The person wrote this in answer to your suggestion: \"{about}\")")
            }
            None => text,
        };
        self.start_ask(text);
    }

    /// Attaches a file to what the person asks next, and opens the composer if it is not open.
    fn attach(&mut self,path:PathBuf){self.stage_file(path);}

    /// Explicit local table import. No agent tuning or automatic fallback.
    fn open_file(&mut self, path: PathBuf) {
        use std::os::unix::process::CommandExt;
        let agent=String::from("engine");
        let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        self.spaces_at_ask = Some((self.world.spaces.keys().cloned().collect(), Instant::now()));
        let mut cmd = std::process::Command::new(medium_store::extra::home().join("medium"));
        cmd.arg("open").arg(&path).env("KITSUNE_LOCAL_TABLE","1").env("MEDIUM_OWNER", std::process::id().to_string()).process_group(0).stdin(std::process::Stdio::null());
        let Ok(report)=result::capture(&mut cmd) else{self.say("Could not create a private result file.");return};
        match cmd.spawn() {
            Ok(child) => {
                let links=self.current_links();
                self.clear_files();
                self.asking=None;
                self.say(format!("Opening {name}."));
                let id = self.store.asks(1).ok().and_then(|a| a.first().map(|k| k.id + 1)).unwrap_or(0);
                self.jobs.push(Job { links,report:Some(report),source:self.space.clone(),id, agent, text: format!("Open {name}"), space: "origin".into(), child, started: Instant::now() });
                self.refresh_side_tables();
            }
            Err(e) => self.say(format!("Could not open {name}: {e}")),
        }
    }

    /// Starts the engine on a request about the space on screen.
    fn start_ask(&mut self, text: String) {
        // the command line runs the whole request: plan, frame, parallel builders. It lives in its own
        // process group so that Stop ends every agent it started.
        use std::os::unix::process::CommandExt;
        let Some(agent) = self.agent.clone().or_else(medium_store::extra::which_agent) else {
            self.asking = Some(text);
            self.onboard = true;
            return;
        };
        // an agent that says it is signed out would only fail: offer the sign-in first, once. A second send
        // goes through, for someone signed in a way the agent does not report.
        if !self.setup_asked && medium_store::extra::readiness(&agent) == Some(false) {
            self.setup_asked = true;
            self.asking = Some(text);
            self.onboard = true;
            return;
        }
        let me = medium_store::extra::home().join("medium");
        let destination=self.destination().to_string();
        if destination == "origin" {
            self.spaces_at_ask = Some((self.world.spaces.keys().cloned().collect(), Instant::now()));
        }
        let mut cmd = std::process::Command::new(&me);
        cmd.args(["ask", "--space", &destination]);
        for f in &self.attached {
            cmd.arg("--file").arg(f);
        }
        cmd.arg(&text).env("MEDIUM_AGENT", &agent).env("MEDIUM_OWNER", std::process::id().to_string()).process_group(0).stdin(std::process::Stdio::null());
        let Ok(report)=result::capture(&mut cmd) else{self.asking=Some(text);self.say("Could not create a private result file.");return};
        match cmd.spawn() {
            Ok(child) => {
                let links=self.current_links();
                self.clear_files();
                self.store.note_activity(&destination, "starting");
                self.say(format!("{} is starting on it.", nice(&agent)));
                let id = self.store.asks(1).ok().and_then(|a| a.first().map(|k| k.id + 1)).unwrap_or(0);
                self.jobs.push(Job { links,report:Some(report),source:self.space.clone(),id, agent, text, space: destination, child, started: Instant::now() });
                self.refresh_side_tables();
            }
            Err(e) => {self.asking=Some(text); self.say(format!("Could not start: {e}"));},
        }
    }

    /// Moves typing to the next (or previous) place to type, in the order the space declares them: Tab.
    fn tab(&mut self, back: bool) {
        let Some(p) = &self.proj else { return };
        let inputs: Vec<String> = (0..p.ids.len()).filter(|&e| p.edits[e] && !p.hidden(e)).map(|e| p.ids[e].clone()).collect();
        if inputs.is_empty() {
            return;
        }
        let now = self.editing.as_ref().and_then(|e| inputs.iter().position(|i| *i == e.0));
        let next = match (now, back) {
            (Some(i), false) => (i + 1) % inputs.len(),
            (Some(i), true) => (i + inputs.len() - 1) % inputs.len(),
            (None, false) => 0,
            (None, true) => inputs.len() - 1,
        };
        let id = inputs[next].clone();
        self.leave_edit();
        self.press(id);
    }

    /// Runs the action of a part whose `keys` match this key press. True if one did.
    fn shortcut(&mut self, key: &Key, cmd: bool, shift: bool, alt: bool) -> bool {
        let Some(name) = key_name(key) else { return false };
        let Some(p) = &self.proj else { return false };
        let hit = (0..p.ids.len()).filter(|&e| !p.hidden(e)).find(|&e| p.text(e, "keys").is_some_and(|k| keys_match(&k, &name, cmd, shift, alt))).map(|e| p.ids[e].clone());
        match hit {
            Some(id) => {
                self.press(id);
                true
            }
            None => false,
        }
    }

    /// Typing moves elsewhere: a field keeps what was typed; text whose typing runs an action (sending a
    /// message, say) is let go without running it, since only Return means "do it".
    fn leave_edit(&mut self) {
        if !self.private_edit() && self.editing.as_ref().is_some_and(|e| e.1.is_empty()) {
            self.editing = None;
            self.rebuild(false);
        } else {
            self.finish_edit();
        }
    }

    fn finish_edit(&mut self) {
        if self.private_edit(){
            self.private_input=None;
            self.password_draft=self.editing.take();
            self.rebuild(false);
            return
        }
        let Some((id, target, text)) = self.editing.take() else { return };
        self.rebuild(false);
        if target.is_empty() {
            let space = self.space.clone();
            self.commit(vec![json!({"op": "activate", "space": space, "id": id, "typed": text})]);
            return;
        }
        let was_number = self.node(&target).is_some_and(|n| n["value"].is_number());
        let value = match text.trim().replace(',', "").parse::<f64>() {
            Ok(x) if was_number && x.is_finite() => json!(x),
            _ if was_number => {
                self.say("That field holds a number.");
                return;
            }
            _ => json!(text),
        };
        let space = self.space.clone();
        self.commit(vec![json!({"op": "patch", "space": space, "id": target, "fields": {"value": value}, "hold": true})]);
    }

    // ---- drawing ----
    fn mono(&self, out: &mut Vec<Cmd>, s: &str, at: Point, size: f64, c: Rgba) -> f64 {
        out.push(shape(Affine::translate(at.to_vec2()) * self.fonts.layout_with(s, size, Face::MONO), Some(Paint::Solid(c)), None));
        self.fonts.width_with(s, size, Face::MONO)
    }
    fn pill(&self, out: &mut Vec<Cmd>, label: &str, right: f64, top: f64, tone: Rgba, d: f64) -> Rect {
        let size = 11.5 * d;
        let lw = self.fonts.width(label, size);
        let r = Rect::new(right - lw - 30.0 * d, top, right, top + 24.0 * d);
        out.push(shape(RoundedRect::from_rect(r, 12.0 * d).to_path(0.1), Some(Paint::Solid(alpha(tone, 0.14))), None));
        out.push(shape(Circle::new((r.x0 + 12.0 * d, r.y0 + 12.0 * d), 3.0 * d).to_path(0.1), Some(Paint::Solid(tone)), None));
        out.push(shape(Affine::translate((r.x0 + 21.0 * d, r.y0 + 5.0 * d)) * self.fonts.layout(label, size), Some(Paint::Solid(tone)), None));
        r
    }
    /// A line icon from the engine's set, centred on `at`.
    fn icon(&self, out: &mut Vec<Cmd>, name: &str, at: Point, size: f64, c: Rgba) {
        let k = size / 24.0;
        let (path, filled) = medium_render::icon(name).unwrap_or_default();
        let at = Affine::translate((at.x - size / 2.0, at.y - size / 2.0)) * Affine::scale(k);
        out.push(if filled { shape(at * path, Some(Paint::Solid(c)), None) } else { shape(at * path, None, Some((Paint::Solid(c), 1.6 * k))) });
    }
    /// What a running request is doing now, in a few words, and how far along it is when that is known. Read
    /// from what the engine and its agents have said since the request started.
    fn stage(&self, j: &Job) -> (String, Option<f64>) {
        let secs = j.started.elapsed().as_secs_f64();
        if self.budget["waiting"].as_array().is_some_and(|a|a.iter().any(|pid|pid==j.child.id())){
            if self.budget["limit"]==0{return ("Pausing to protect your Mac".into(),None)}
            if !self.build_feed.iter().any(|s|s.ask==j.id && s.status=="active"){
                return ("Getting the next section ready".into(),None)
            }
        }
        if let Some(summary)=build_status::summary(&self.build_feed,j.id){return summary}
        let since: Vec<&(i64, f64, String, String, String, String)> = self.stream.iter().filter(|r| r.1 <= secs + 1.0 && r.2 != HUMAN).collect();
        let quiet = since.iter().map(|r| r.1).fold(secs, f64::min) > 80.0;
        let said = |who: &str, start: &str| since.iter().any(|r| (who.is_empty() || r.2 == who) && r.5.starts_with(start));
        let (stage, part) = if let Some(hint)=since.iter().rev().find(|r|r.2=="guide" && r.5.starts_with("Ready ·") && r.1<=secs && (r.4==j.space || j.space=="origin" && r.4==self.space)){
            (hint.5.clone(),Some(0.97))
        } else if j.text.starts_with("Open ") && since.iter().any(|r| r.2 == "guide") {
            ("Data ready · Preparing tips".to_string(), None)
        } else if j.text.starts_with("Open ") && !since.iter().any(|r| r.2 == "planner") {
            ("Reading the file".to_string(), None)
        } else if since.iter().any(|r| r.2 == "guide") {
            ("Preparing your next steps".to_string(), Some(0.97))
        } else if said("planner", "finished") {
            ("Finishing".to_string(), Some(0.95))
        } else if said("critic", "") || said("planner", "pass 2 done") {
            let rounds = since.iter().filter(|r| r.2 == "critic" && r.5.starts_with("pass 3")).count().max(1) as f64;
            ("Checking and polishing".to_string(), Some((0.74 + 0.07 * rounds).min(0.94)))
        } else if let Some(total) = since.iter().find(|r| r.2 == "planner" && r.5.starts_with("pass 1 of 3")).and_then(|r| r.5.split("the frame: ").nth(1)).and_then(|t| t.split(' ').next()).and_then(|n| n.parse::<f64>().ok()).filter(|n| *n > 0.0) {
            let built = since.iter().filter(|r| r.5.starts_with("built ")).count() as f64;
            (format!("Building · {} of {} parts", built.min(total), total), Some(0.3 + 0.44 * (built / total).min(1.0)))
        } else if j.space != "origin" {
            ("Changing this app".to_string(), None)
        } else {
            ("Designing the layout".to_string(), Some(0.28 * (1.0 - (-secs / 25.0).exp())))
        };
        (if quiet { format!("{stage} · taking longer than usual") } else { stage }, part)
    }
    /// Text shortened to fit a width, ending in an ellipsis when something was left out: never a word
    /// sliced mid-letter by the edge of its box.
    fn fitted(&self, s: &str, size: f64, room: f64) -> String {
        if self.fonts.width(s, size) <= room {
            return s.to_string();
        }
        let mut out: String = s.to_string();
        while !out.is_empty() && self.fonts.width(&format!("{}…", out.trim_end()), size) > room {
            out.pop();
        }
        format!("{}…", out.trim_end())
    }
    /// What a set of operations would change, drawn from the kernel's own result on a copy of the world:
    /// the parts that come out different, placed where they would be, and the box around them.
    fn ghost(&self, p: &Projection, view: Affine, ops: &[J]) -> (Option<Rect>, Vec<Cmd>) {
        let mut anchor: Option<Rect> = None;
        let mut ghosts: Vec<Cmd> = vec![];
        if let Ok((next, _)) = apply_batch(&self.world, ops) {
            if let Some(np) = next.space(&self.space).ok().and_then(|n| project_with(n, &next.library, self.time(), &self.fonts).ok()) {
                let changed: Vec<&String> = np.ids.iter().enumerate().filter(|(e, id)| p.row(id) != Some(np.rows[*e].as_slice())).map(|(_, id)| id).collect();
                if !changed.is_empty() {
                    // Cover the previous text too when the replacement is shorter.
                    if let [op] = ops {
                        if op["space"] == self.space && op["op"] == "patch" && op["fields"].get("text").is_some() {
                            if let Some(bounds) = op["id"].as_str().and_then(|id| p.index.get(id)).and_then(|&i| p.bounds(i)) {
                                anchor = Some(view.transform_rect_bbox(Rect::new(bounds[0], bounds[1], bounds[2], bounds[3])));
                            }
                        }
                    }
                    let ghost = commands_for(&next, &self.space, &np, self.time(), &self.fonts, 0, 1.0);
                    for g in ghost {
                        if let Cmd::Draw(mut i) = g {
                            if !changed.iter().any(|id| i.source.ends_with(&format!("/{id}"))) {
                                continue;
                            }
                            i.path = view * i.path;
                            i.bounds = view.transform_rect_bbox(i.bounds);
                            anchor = Some(anchor.map_or(i.bounds, |a| a.union(i.bounds)));
                            let fade = |p: Paint| match p {
                                Paint::Solid(c) => Paint::Solid(alpha(c, 0.8)),
                                other => other,
                            };
                            i.fill = i.fill.map(fade);
                            i.stroke = i.stroke.map(|(p, sw)| (fade(p), sw * view.as_coeffs()[0]));
                            i.source.clear();
                            ghosts.push(Cmd::Draw(i));
                        }
                    }
                }
            }
        }
        (anchor, ghosts)
    }

    fn text(&self, out: &mut Vec<Cmd>, s: &str, at: Point, size: f64, c: Rgba) -> f64 {
        out.push(shape(Affine::translate(at.to_vec2()) * self.fonts.layout(s, size), Some(Paint::Solid(c)), None));
        self.fonts.width(s, size)
    }

    /// A menu the window draws itself, opening from a button: one row for each thing it can do, with a line
    /// under each saying what that is. It opens downwards, or upwards when there is no room below. Returns
    /// its panel and its rows (and whether each can be chosen), for the keys.
    fn menu_list(&self, out: &mut Vec<Cmd>, presses: &mut Vec<(Rect, Press)>, rows: Vec<(&str, String, String, bool, bool, Press)>, button: Rect, to_right: bool, marks: bool, d: f64) -> (Rect, Vec<(Rect, bool)>) {
        let (w, h) = self.size();
        let ink = theme_in(&self.world, &self.space, "ink", "#ededed");
        let mut surface = theme_in(&self.world, &self.space, "surface", "#19191b");
        surface[3] = 255;
        let mw = rows.iter().map(|r| self.fonts.width(&r.1, 13.0 * d).max(self.fonts.width(&r.2, 11.0 * d))).fold(0.0, f64::max) + 86.0 * d;
        let (rh, mh) = (44.0 * d, rows.len() as f64 * 44.0 * d + 12.0 * d);
        let x0 = if to_right { (button.x1 - mw).max(8.0 * d) } else { button.x0.min(w - mw - 8.0 * d).max(8.0 * d) };
        let y0 = if button.y1 + 6.0 * d + mh < h - 8.0 * d { button.y1 + 6.0 * d } else { (button.y0 - 6.0 * d - mh).max(8.0 * d) };
        let panel = Rect::new(x0, y0, x0 + mw, y0 + mh);
        out.push(Cmd::Shadow { rect: panel, radius: 12.0 * d, blur: 26.0 * d, color: [0, 0, 0, 130] });
        out.push(shape(RoundedRect::from_rect(panel, 12.0 * d).to_path(0.1), Some(Paint::Solid(surface)), Some((Paint::Solid(alpha(ink, 0.2)), 1.0 * d))));
        presses.push((panel, Press::Nothing));
        let row = |i: usize| Rect::new(panel.x0 + 6.0 * d, panel.y0 + 6.0 * d + i as f64 * rh, panel.x1 - 6.0 * d, panel.y0 + 6.0 * d + (i + 1) as f64 * rh);
        let pointed = rows.iter().enumerate().any(|(i, r)| r.4 && row(i).contains(self.mouse));
        let mut drawn = vec![];
        for (i, (icon, title, about, checked, enabled, press)) in rows.into_iter().enumerate() {
            let r = row(i);
            drawn.push((r, enabled));
            if enabled && (r.contains(self.mouse) || (!pointed && self.menu_at == Some(i))) {
                out.push(shape(RoundedRect::from_rect(r, 8.0 * d).to_path(0.1), Some(Paint::Solid(alpha(ink, 0.08))), None));
            }
            let tone = if enabled { ink } else { alpha(ink, 0.4) };
            let at = Point::new(r.x0 + 20.0 * d, r.center().y);
            if marks && i > 0 { agent_mark(out, icon, at, 16.0 * d, tone) } else { self.icon(out, icon, at, 16.0 * d, tone) }
            self.text(out, &title, Point::new(r.x0 + 40.0 * d, r.y0 + 5.0 * d), 13.0 * d, tone);
            self.text(out, &about, Point::new(r.x0 + 40.0 * d, r.y0 + 23.0 * d), 11.0 * d, alpha(ink, if enabled { 0.5 } else { 0.32 }));
            if checked {
                self.icon(out, "check", Point::new(r.x1 - 16.0 * d, r.center().y), 14.0 * d, YOU);
            }
            presses.push((r, if enabled { press } else { Press::Nothing }));
        }
        (panel, drawn)
    }

    /// Every dialog the window opens looks the same: the rest of the window dims a little, and the dialog
    /// is one quiet sheet with a fine edge.
    pub(crate) fn dialog(&self, out: &mut Vec<Cmd>, card: Rect, fill: Rgba, d: f64) {
        let (w, h) = self.size();
        let ink = theme_in(&self.world, &self.space, "ink", "#ededed");
        out.push(shape(Rect::new(0.0, 0.0, w, h).to_path(0.1), Some(Paint::Solid(if self.light { [16, 35, 46, 52] } else { [0, 5, 9, 150] })), None));
        out.push(Cmd::Shadow { rect: card + vello::kurbo::Vec2::new(0.0, 4.0 * d), radius: 12.0 * d, blur: 30.0 * d, color: [0, 0, 0, 120] });
        out.push(shape(RoundedRect::from_rect(card, 12.0 * d).to_path(0.1), Some(Paint::Solid([fill[0], fill[1], fill[2], 255])), Some((Paint::Solid(alpha(ink, 0.14)), 1.0 * d))));
    }

    fn display_name(&self)->String{
        if self.space=="origin"{return "Home".into()}
        if self.space=="company"{return "Company".into()}
        self.world.space("origin").ok().and_then(|n|n.get(&format!("{}_name",self.space)))
            .and_then(|t|t["text"].as_str())
            .or_else(||self.world.space(&self.space).ok().and_then(|n|n.get("title"))
                .and_then(|t|t["text"].as_str().or(t["value"].as_str())))
            .map_or_else(||self.space.replace('_'," "),str::to_string)
    }

    fn overlays(&mut self, dt: f64) -> (Vec<Cmd>, bool) {
        let mut out = vec![];
        // an open menu is drawn last, above everything else the window puts on screen
        let mut menu_out: Vec<Cmd> = vec![];
        let mut menu_presses: Vec<(Rect, Press)> = vec![];
        let mut busy = false;
        let view = self.view();
        let d = self.dpi();
        let u = self.chrome();
        let (w, h) = self.size();
        let bg = theme_in(&self.world, &self.space, "bg", "#06141b");
        // the open menu as drawn this frame, and where the kitsune sits (its centre and size)
        let mut menu_drawn: Option<(Rect, Vec<(Rect, bool)>)> = None;
        let mut fox_spot: Option<(Point, f64)> = None;
        // the panels that close when the person clicks anywhere else
        let mut side: Vec<Rect> = vec![];
        // nothing the cursors' cards put near the bottom goes under the dock
        let low = h - if self.at_ease() { (DOCK_INSET + DOCK_FOLDED + 8.0) * u } else { self.ribbon() };
        // the window's own marks are drawn in the world's theme, so restyling the world restyles them
        #[allow(non_snake_case)]
        let (SURFACE, LINE, INK, DARK, MUTED, WARN, GOOD) = (
            alpha(theme_in(&self.world, &self.space, "surface", "#19191b"), 0.97), theme_in(&self.world, &self.space, "line", "#ffffff1c"), theme_in(&self.world, &self.space, "ink", "#ededed"), bg,
            theme_in(&self.world, &self.space, "ink3", "#ffffff78"), theme_in(&self.world, &self.space, "warn", "#f5b955"), theme_in(&self.world, &self.space, "good", "#5fd3a3"),
        );
        self.presses.clear();
        self.refresh_quick(false);
        let Some(p) = &self.proj else { return (out, false) };
        let screen_box = |id: &str| p.index.get(id).and_then(|&e| p.bounds(e)).map(|b| view.transform_rect_bbox(Rect::new(b[0], b[1], b[2], b[3])));

        // Fade only the overflowing end of the home page. Once scrolled
        // to the last card, leave all its content fully opaque.
        if self.space=="origin" && self.fills_window() {
            if let (Some(&e),Some(page))=(p.index.get("home"),screen_box("home")){
                let left=p.content_height(e)-p.geom(e).3-p.offsets.get(&e).copied().unwrap_or(0.);
                if left>0.5 {
                    let end=page.y1;
                    let start=end-(left*view.as_coeffs()[0]).min(38.*d);
                    out.push(shape(Rect::new(page.x0,start,page.x1,end+1.).to_path(0.1),
                        Some(Paint::Fade{from:Point::new(0.,end),to:Point::new(0.,start),color:bg}),None));
                }
            }
        }

        // claimed parts: a dashed outline in the owner's colour, so it is clear who is working where
        for c in self.claims.clone().into_iter().filter(|c| c.space == self.space) {
            let col = hue(&c.author);
            let area = match &c.entity {
                Some(id) => screen_box(id).or_else(|| {
                    // a group with no layout has no box of its own: use what it holds
                    let inside: Vec<Rect> = p.ids.iter().enumerate().filter(|(e, i)| i.starts_with(&format!("{id}.")) || p.parent[*e].is_some_and(|g| &p.ids[g] == id)).filter_map(|(e, _)| p.bounds(e)).map(|b| view.transform_rect_bbox(Rect::new(b[0], b[1], b[2], b[3]))).collect();
                    inside.into_iter().reduce(|a, b| a.union(b))
                }),
                None => None,
            };
            let label = format!("{} · {}", c.author, c.entity.as_deref().unwrap_or(&c.space));
            if let Some(r) = area {
                let r = r.inflate(8.0 * d, 8.0 * d);
                out.push(Cmd::Draw(medium_render::Item { source: String::new(), path: RoundedRect::from_rect(r, 12.0 * d).to_path(0.1), fill: Some(Paint::Solid(alpha(col, 0.025))), stroke: Some((Paint::Solid(alpha(col, 0.55)), 1.2 * d)), dash: 5.0 * d, bounds: r }));
                let lw = self.fonts.width(&label, 11.0 * d);
                let tag = Rect::new(r.x1 - lw - 18.0 * d, r.y0 - 10.0 * d, r.x1 - 4.0 * d, r.y0 + 10.0 * d);
                out.push(shape(RoundedRect::from_rect(tag, 10.0 * d).to_path(0.1), Some(Paint::Solid(col)), None));
                out.push(shape(Affine::translate((tag.x0 + 7.0 * d, tag.y0 + 4.0 * d)) * self.fonts.layout_with(&label, 11.0 * d, Face { weight: 560.0, ..Face::SANS }), Some(Paint::Solid(DARK)), None));
            }
        }

        // what just changed
        self.pulses.retain(|(_, t, _)| t.elapsed().as_secs_f64() < 1.6);
        for (id, t, c) in &self.pulses {
            if let Some(r) = screen_box(id) {
                let a = 1.0 - t.elapsed().as_secs_f64() / 1.6;
                let grow = 3.0 * d + (1.0 - a) * 7.0 * d;
                out.push(shape(RoundedRect::from_rect(r.inflate(grow, grow), 5.0 * d).to_path(0.1), None, Some((Paint::Solid(alpha(*c, a * 0.9)), 1.5 * d))));
                busy = true;
            }
        }
        // hover and selection
        if let Some(r) = self.hover.as_deref().filter(|_| self.edit_mode && !p.uses_pointer).and_then(screen_box) {
            out.push(shape(RoundedRect::from_rect(r.inflate(4.0 * d, 4.0 * d), 6.0 * d).to_path(0.1), Some(Paint::Solid(alpha(INK, 0.035))), Some((Paint::Solid(alpha(INK, 0.16)), 1.0 * d))));
        }
        if let Some(r) = self.inspect.as_deref().filter(|_| self.edit_mode).and_then(screen_box) {
            out.push(shape(RoundedRect::from_rect(r.inflate(5.0 * d, 5.0 * d), 4.0 * d).to_path(0.1), None, Some((Paint::Solid(YOU), 1.2 * d))));
        }
        // typing in place. The part itself draws the text (see `rebuild`); the window adds only the caret and
        // the selection, placed by the same line breaking the part is drawn with.
        if let Some((id, _, buf)) = &self.editing {
            let masked;
            let buf=if self.private_edit(){masked=password::mask(buf);&masked}else{buf};
            if let Some((e, r)) = p.index.get(id.as_str()).and_then(|&e| screen_box(id).map(|r| (e, r))) {
                let k = view.as_coeffs()[0] * p.placement(e).0;
                let size = p.num(e, "size", 16.0);
                let face = Face::of(medium_kernel::layout::Font::of(p, e), p.num(e, "weight", 400.0), 0.0);
                let align = match p.text(e, "align").as_deref() { Some("center") => 0.5, Some("right") => 1.0, _ => 0.0 };
                let wrap = p.wrap[e].unwrap_or(0.0);
                let set = if wrap > 0.0 { self.fonts.wrap(buf, size, face, wrap) } else { buf.clone() };
                // the caret's line and the text before it on that line: a break put inside a long word is
                // not a character of the text
                // when only some lines are shown, `rebuild` has already said where the caret is among them
                let shown = p.text(e, "text").unwrap_or_default();
                let (row, before) = self.edit_caret.clone().unwrap_or_else(|| caret_at(buf, &set, self.caret));
                let lines: Vec<&str> = if self.edit_caret.is_some() { shown.split('\n').collect() } else { set.split('\n').collect() };
                let lh = size * 1.25 * k;
                let line_x = |l: &str| r.x0 + (r.width() - self.fonts.width_with(l, size, face) * k) * align;
                let accent = theme_in(&self.world, &self.space, "accent", "#e8855a");
                if self.sel_all && !buf.is_empty() {
                    for (n, l) in lines.iter().enumerate() {
                        let (x0, sw) = (line_x(l), self.fonts.width_with(l, size, face) * k);
                        out.push(shape(RoundedRect::from_rect(Rect::new(x0 - 1.0 * d, r.y0 + lh * n as f64, x0 + sw + 1.0 * d, r.y0 + lh * (n + 1) as f64), 3.0 * d).to_path(0.1), Some(Paint::Solid(alpha(accent, 0.32))), None));
                    }
                }
                // steady while keys are landing, breathing when the hand rests
                let rest = self.last_key.elapsed().as_secs_f64();
                let glow = if rest < 0.5 { 1.0 } else { 0.5 + 0.5 * ((rest - 0.5) * std::f64::consts::PI * 1.6).cos() };
                let cx = line_x(lines.get(row).copied().unwrap_or("")) + self.fonts.width_with(&before, size, face) * k;
                let top = r.y0 + lh * row as f64 + size * k * 0.04;
                out.push(shape(Line::new((cx + 0.5 * d, top), (cx + 0.5 * d, top + size * k * 1.16)).to_path(0.1), None, Some((Paint::Solid(alpha(accent, 0.25 + 0.75 * glow)), 1.6 * d))));
                self.soon(if rest < 0.5 { 120 } else { 33 });
            }
        }

        // proposals: what would change, drawn faintly, with the decision next to it
        let pending = self.proposals.clone();
        let mut shelf = 18.0 * d;
        for prop in &pending {
            let c = hue(&prop.author);
            let (anchor, mut ghosts) = self.ghost(p, view, &prop.ops);
            if let Some(a) = anchor {
                // the proposed version is shown in place of the current one, on its own backing, inside a frame
                let a = a.inflate(8.0 * d, 8.0 * d);
                out.push(shape(RoundedRect::from_rect(a, 10.0 * d).to_path(0.1), Some(Paint::Solid(alpha(bg, 0.96))), Some((Paint::Solid(alpha(c, 0.6)), 1.0 * d))));
                out.append(&mut ghosts);
            }
            let at = anchor.map_or(Point::new(18.0 * d, shelf), |a| Point::new(a.x0, if a.y1 + 40.0 * d < h - 60.0 * d { a.y1 + 8.0 * d } else { (a.y0 - 38.0 * d).max(6.0 * d) }));
            if anchor.is_none() {
                shelf += 34.0 * d;
            }
            let size = 12.0 * d;
            let label = format!("{} proposes · {}", nice(&prop.author), plain(&prop.note));
            let lw = self.fonts.width(&label, size);
            let pill = Rect::new(at.x, at.y, at.x + lw + 176.0 * d, at.y + 30.0 * d);
            out.push(shape(RoundedRect::from_rect(pill, 15.0 * d).to_path(0.1), Some(Paint::Solid(SURFACE)), Some((Paint::Solid(LINE), 1.0 * d))));
            out.push(shape(Circle::new((at.x + 14.0 * d, at.y + 15.0 * d), 3.0 * d).to_path(0.1), Some(Paint::Solid(c)), None));
            self.text(&mut out, &label, Point::new(at.x + 24.0 * d, at.y + 8.0 * d), size, INK);
            let yes = Rect::new(pill.x1 - 140.0 * d, at.y + 4.0 * d, pill.x1 - 74.0 * d, at.y + 26.0 * d);
            let no = Rect::new(pill.x1 - 70.0 * d, at.y + 4.0 * d, pill.x1 - 5.0 * d, at.y + 26.0 * d);
            out.push(shape(RoundedRect::from_rect(yes, 11.0 * d).to_path(0.1), Some(Paint::Solid(INK)), None));
            self.text(&mut out, "Accept", Point::new(yes.x0 + 13.0 * d, yes.y0 + 4.0 * d), size, DARK);
            out.push(shape(RoundedRect::from_rect(no, 11.0 * d).to_path(0.1), Some(Paint::Solid(alpha(INK, 0.07))), None));
            self.text(&mut out, "Reject", Point::new(no.x0 + 14.0 * d, no.y0 + 4.0 * d), size, alpha(INK, 0.75));
            self.presses.push((yes, Press::Accept(prop.id)));
            self.presses.push((no, Press::Reject(prop.id)));
        }

        // who is here. While an author's objects are appearing, that author's cursor is at the one appearing now.
        let space = self.space.clone();
        let now = Instant::now();
        let mut drawing: HashMap<String, (Instant, Point)> = HashMap::new();
        for (source, (t, who)) in &self.fresh {
            if source.split_once('/').is_some_and(|(s,_)|s==space) && *t <= now && drawing.get(who).is_none_or(|(best, _)| t > best) {
                if let Some(at) = source.split_once('/').and_then(|(_, id)| p.centre_of(id)) {
                    drawing.insert(who.clone(), (*t, Point::new(at.0, at.1)));
                }
            }
        }
        // the guide points from its suggestion card; a second cursor of its own would only sit on the content
        let reduced=self.reduced_motion();
        let viewport=view.inverse().transform_rect_bbox(Rect::new(0.,self.crown(),w,low));
        let mut balloons=vec![];
        let mut cursors:Vec<_>=self.cursors.values_mut().filter(|c| c.presence.space==space && c.presence.author!="guide").collect();
        cursors.sort_by(|a,b|a.presence.author.cmp(&b.presence.author));
        for c in cursors {
            let step=self.build_feed.iter().find(|s|s.status=="active" && s.space==space && s.author==c.presence.author);
            let target=if let Some(s)=step{
                let Some((point,region))=build_status::target(p,&s.anchor,&mut c.focus,viewport,&self.fresh,&space,now)
                    else{c.trail.clear();continue};
                if !region.contains(c.at){
                    c.reset();
                    c.at=point;
                }
                point
            }else{
                if !c.section.is_empty(){continue}
                // in an application nobody is building any more, whoever has stopped leaves what they made in view
                if !self.edit_mode && self.jobs.is_empty() && c.presence.age_seconds>3. && !drawing.contains_key(&c.presence.author){
                    c.trail.clear();
                    continue
                }
                drawing.get(&c.presence.author).map(|d| d.1).unwrap_or(Point::new(c.presence.x,c.presence.y))
            };
            busy |= c.step(target,dt,now,reduced);
            let col=hue(&c.presence.author);
            let tip=view*c.at;
            if c.trail.len()>2{
                let mut trail=BezPath::new();
                let tail=view*c.trail[0].0;
                trail.move_to(tail);
                for i in 1..c.trail.len()-1{
                    let a=view*c.trail[i].0;
                    trail.quad_to(a,a.midpoint(view*c.trail[i+1].0));
                }
                trail.line_to(tip);
                if (tail-tip).hypot()>d{
                    out.push(shape(trail,None,Some((Paint::Fade{from:tip,to:tail,color:alpha(col,0.68)},3.*d))));
                }
            }
            let mut arrow = BezPath::new();
            for (i, (ax, ay)) in [(0.0, 0.0), (17.0, 7.0), (7.5, 10.0), (4.5, 19.0)].iter().enumerate() {
                let q = (tip.x + ax * d, tip.y + ay * d);
                if i == 0 { arrow.move_to(q) } else { arrow.line_to(q) }
            }
            arrow.close_path();
            out.push(shape(arrow, Some(Paint::Solid(col)), Some((Paint::Solid(DARK), 1.2 * d))));
            if let Some(step)=step{
                let card=build_status::position(tip,w,low,d,&balloons);
                balloons.push(card);
                let base=RoundedRect::from_rect(card,10.*d).to_path(0.1);
                out.push(shape(base,Some(Paint::Solid(SURFACE)),Some((Paint::Solid(alpha(col,0.8)),1.25*d))));
                let dot=RoundedRect::from_rect(Rect::new(card.x0+11.*d,card.y0+12.*d,card.x0+19.*d,card.y0+20.*d),4.*d);
                out.push(shape(dot.to_path(0.1),Some(Paint::Solid(col)),None));
                let mut line=|text:&str,dx:f64,dy:f64,weight:f32,color:Rgba|{
                    let font=Face{weight,..Face::SANS};
                    let mut fitted=text.to_owned();
                    let mut clipped=false;
                    while !fitted.is_empty() && self.fonts.width(&fitted,13.*d)>card.width()-(dx+18.)*d{
                        fitted.pop();clipped=true;
                    }
                    if clipped{fitted.push('…')}
                    let pos=Affine::translate((card.x0+dx*d,card.y0+dy*d));
                    out.push(shape(pos*self.fonts.layout_with(&fitted,12.5*d,font),Some(Paint::Solid(color)),None));
                };
                line(&nice(&step.author),25.,8.,650.,INK);
                let rows=build_status::lines(step,&self.build_feed);
                line(&rows[0],11.,27.,560.,INK);
                line(&rows[1],11.,45.,440.,INK);
                line(&rows[2],11.,63.,420.,if step.age>=15.{WARN}else{MUTED});
                continue
            }
            let size = 12.0 * d;
            let fresh = c.presence.age_seconds < 20.0 && !c.presence.intent.is_empty();
            let label = if fresh { format!("{} · {}", nice(&c.presence.author), plain(&c.presence.intent)) } else { nice(&c.presence.author) };
            let lw = self.fonts.width(&label, size);
            let x=(tip.x+16.*d).min(w-lw-26.*d).max(6.*d);
            let y=if tip.y+43.*d>h {tip.y-30.*d}else{tip.y+16.*d};
            let mut tag=Rect::new(x,y,x+18.*d+lw,y+23.*d);
            // two builders at one part: the second name goes under the first, not over it
            for _ in 0..8 {
                let Some(other)=balloons.iter().find(|b:&&Rect|b.intersect(tag).area()>0.) else{break};
                tag=tag+vello::kurbo::Vec2::new(0.,other.y1+4.*d-tag.y0);
            }
            balloons.push(tag);
            out.push(shape(RoundedRect::from_rect(tag, 7.0 * d).to_path(0.1), Some(Paint::Solid(col)), None));
            out.push(shape(Affine::translate((tag.x0 + 9.0 * d, tag.y0 + 5.0 * d)) * self.fonts.layout_with(&label, size, Face { weight: 560.0, ..Face::SANS }), Some(Paint::Solid(DARK)), None));
        }
        let age=self.mouse_moved.elapsed().as_secs_f64();
        if age<1.2 && self.down.is_none() && !self.cursors.is_empty() && !reduced && self.asking.is_none() && self.desk.is_none(){
            let m=self.mouse;
            let opacity=((1.2-age)/0.25).min(1.);
            let x=(m.x+16.*d).min(w-40.*d);
            let y=if m.y+44.*d>h{m.y-27.*d}else{m.y+20.*d};
            let tag=Rect::new(x,y,x+34.*d,y+21.*d);
            out.push(shape(RoundedRect::from_rect(tag,7.*d).to_path(0.1),Some(Paint::Solid(alpha(YOU,opacity))),None));
            self.text(&mut out,"you",Point::new(x+7.*d,y+3.*d),12.*d,alpha(DARK,opacity));
            busy|=age>0.95;
        }

        // inspector: the object's definition next to the object
        if let Some(id) = self.inspect.clone() {
            if let (Some(node), Some(row)) = (self.node(&id), p.row(&id)) {
                let _ = d;
                let _ = (row, &node, GOOD);
                // what it is, in words, and a place to say what it should do; nothing about how it is stored
                let what = self.world.space(&self.space).map(|n| medium_kernel::describe_part(n, &id)).unwrap_or_default();
                let what: String = what.chars().take(90).collect();
                let pw = self.fonts.width(&what, 13.0 * d).max(330.0 * d) + 32.0 * d;
                // the edit read in what is typed so far: drawn where it would land, before anything is committed
                let reading = self.quick.as_ref().filter(|(i, ..)| *i == id).map(|(_, _, _, r)| r.clone());
                if let Some(Ok(q)) = &reading {
                    let you = alpha(YOU, 0.9);
                    let (anchor, mut ghosts) = self.ghost(p, view, &q.ops);
                    let was = screen_box(&id).or_else(|| screen_box(&format!("{id}.0")));
                    if q.gone {
                        // nothing to draw in its place: mark what goes
                        if let Some(r) = was {
                            let r = r.inflate(4.0 * d, 4.0 * d);
                            out.push(shape(RoundedRect::from_rect(r, 6.0 * d).to_path(0.1), Some(Paint::Solid(alpha(bg, 0.72))), Some((Paint::Solid(you), 1.4 * d))));
                            out.push(shape(Line::new((r.x0, r.y0), (r.x1, r.y1)).to_path(0.1), None, Some((Paint::Solid(you), 1.4 * d))));
                        }
                    } else if let Some(a) = anchor {
                        let cover = was.map_or(a, |r| r.union(a)).inflate(6.0 * d, 6.0 * d);
                        out.push(shape(RoundedRect::from_rect(cover, 8.0 * d).to_path(0.1), Some(Paint::Solid(alpha(bg, 0.94))), Some((Paint::Solid(you), 1.2 * d))));
                        out.append(&mut ghosts);
                    }
                }
                let ph = if reading.is_some() { 128.0 * d } else { 104.0 * d };
                let panel = Rect::new(w - pw - 16.0 * d, 56.0 * d, w - 16.0 * d, 56.0 * d + ph);
                out.push(shape(RoundedRect::from_rect(panel, 12.0 * d).to_path(0.1), Some(Paint::Solid(SURFACE)), Some((Paint::Solid(LINE), 1.0 * d))));
                self.text(&mut out, &what, Point::new(panel.x0 + 16.0 * d, panel.y0 + 14.0 * d), 13.0 * d, INK);
                self.text(&mut out, "What should this do?", Point::new(panel.x0 + 16.0 * d, panel.y0 + 40.0 * d), 11.5 * d, MUTED);
                let field = Rect::new(panel.x0 + 14.0 * d, panel.y0 + 58.0 * d, panel.x1 - 14.0 * d, panel.y0 + 88.0 * d);
                out.push(shape(RoundedRect::from_rect(field, 8.0 * d).to_path(0.1), Some(Paint::Solid(alpha(INK, 0.05))), Some((Paint::Solid(alpha(INK, 0.22)), 1.0 * d))));
                let shown: String = if self.intent.is_empty() { "say it in words, then press return".into() } else { self.intent.chars().rev().take(60).collect::<Vec<_>>().into_iter().rev().collect() };
                let end = self.text(&mut out, &shown, Point::new(field.x0 + 10.0 * d, field.y0 + 8.0 * d), 12.5 * d, if self.intent.is_empty() { MUTED } else { INK });
                if (self.time() * 2.0) as i64 % 2 == 0 {
                    let cx = field.x0 + 10.0 * d + if self.intent.is_empty() { 0.0 } else { end + 2.0 * d };
                    out.push(shape(Line::new((cx, field.y0 + 7.0 * d), (cx, field.y1 - 7.0 * d)).to_path(0.1), None, Some((Paint::Solid(INK), 1.2 * d))));
                }
                // under the field: what Return will do with these words
                match &reading {
                    Some(Ok(q)) => {
                        let at = Point::new(panel.x0 + 16.0 * d, panel.y0 + 98.0 * d);
                        out.push(shape(Circle::new((at.x + 3.0 * d, at.y + 8.0 * d), 3.0 * d).to_path(0.1), Some(Paint::Solid(YOU)), None));
                        let end = self.text(&mut out, &format!("{}  ·  return applies, ⇧return asks an agent", q.explain), Point::new(at.x + 13.0 * d, at.y), 11.5 * d, INK);
                        if let Some(wn) = &q.warn {
                            self.text(&mut out, &format!("  ·  {wn}"), Point::new(at.x + 13.0 * d + end, at.y), 11.5 * d, WARN);
                        }
                    }
                    Some(Err(_)) => {
                        let who = medium_store::extra::which_agent().unwrap_or_else(|| "an agent".into());
                        self.text(&mut out, &format!("More than a quick edit  ·  return hands it to {who}"), Point::new(panel.x0 + 16.0 * d, panel.y0 + 98.0 * d), 11.5 * d, MUTED);
                    }
                    None => {}
                }
                self.soon(50);
                // clicking inside keeps it open; escape closes it
                self.presses.push((panel, Press::Nothing));
            }
        }

        if self.asking.is_none(){self.prompt=prompt::Prompt::default();}
        // the dock: a tray with a row of tabs (where you are, the files, edit mode) and, under them, one card
        // to type in, with what can be added on its left and who builds and Send on its right. Under an
        // application it floats at the bottom and folds down to its tabs; on the home screen it sits in the
        // page, exactly over the prompt there, so there is only ever one.
        let at_home = self.space == "origin";
        let home_input = self.at_ease() && self.inspect.is_none();
        let anchor = screen_box("ask_box");
        let zoom = view.as_coeffs()[0];
        let anchor = anchor.map(|r| if home_input { Rect::new(r.x0, r.y0, r.x1, r.y1 - self.ask_grown * zoom) } else { r });
        let inline = anchor.filter(|r| home_input && r.y0 >= 0. && r.y1 <= h && r.x0 >= 0. && r.x1 <= w && r.width() >= r.height() * 2.2 && r.height() > 0.
            // (scrolled up under Settings, it is no longer the place to type: the floating dock takes over)
            && (r.y0 >= 44.0 * u || r.x1 < w - 130.0 * u));
        let open = if inline.is_some() { 1.0 } else { self.dock_t * self.dock_t * (3.0 - 2.0 * self.dock_t) };
        let stack_top;
        {
            let buf = self.asking.clone().or_else(|| self.draft.clone()).unwrap_or_default();
            // over the home prompt the dock is that prompt: the same box at the same zoom
            let d = inline.map_or(u, |r| r.height() / DOCK_OPEN);
            let bw = inline.map_or((w * 0.5).clamp(520.0 * d, 720.0 * d).min(w - 2.0 * DOCK_INSET * d), |r| r.width());
            let size = 15.5 * d;
            let pitch = size * 1.3;
            let bottom = h - if inline.is_some() { 10.0 * d } else { DOCK_INSET * d };
            let extra = if self.attached.is_empty() { 0. } else { 92. * d };
            let room = (bottom - (CROWN + 12.) * d - extra).min(h * 0.56);
            let limit = 2 + ((room - DOCK_OPEN * d).max(0.) / pitch).floor() as usize;
            self.prompt.layout(&buf, &self.fonts, size, bw - (2. * DOCK_PAD + 44.) * d, limit.min(if inline.is_some() { 14 } else { 9 }));
            let grown = extra + (self.prompt.visible.max(2) - 2) as f64 * pitch;
            if inline.is_some() && (grown / zoom - self.ask_grown).abs() > 0.5 {
                self.ask_grown = grown / zoom;
                self.hover_dirty = true;
                busy = true;
            }
            let over = if inline.is_some() { 0.0 } else { grown * open };
            if (over - self.dock_grown).abs() > 0.5 {
                self.dock_grown = over;
                busy = true;
            }
            let full = DOCK_OPEN * d + grown;
            let height = DOCK_FOLDED * d + (full - DOCK_FOLDED * d) * open;
            let (x0, y0) = inline.map_or(((w - bw) / 2., bottom - height), |r| (r.x0, r.y0.min(bottom - height)));
            let tray = Rect::new(x0, y0, x0 + bw, y0 + height);
            stack_top = if inline.is_some() { h - 6.0 * u } else { tray.y0 };
            if inline.is_none() || self.light {
                out.push(Cmd::Shadow { rect: tray + vello::kurbo::Vec2::new(0., 2. * d), radius: 12.0 * d, blur: 12.0 * d, color: [0, 0, 0, if self.light { 70 } else { 100 }] });
            }
            let lit = self.asking.is_some() && open > 0.5;
            out.push(shape(RoundedRect::from_rect(tray, 12.0 * d).to_path(0.1), Some(Paint::Solid([bg[0], bg[1], bg[2], 255])), Some((Paint::Solid(alpha(INK, if lit { 0.3 } else { 0.16 })), 1.0 * d))));
            self.presses.push((tray, Press::Ask));
            // the tabs
            let (tab_y, tab_h) = (tray.y0 + DOCK_PAD * d, DOCK_TABS * d);
            let mid = tab_y + tab_h / 2.0;
            let files_dot = if self.attention.count() > 0 { Some([232, 113, 35, 255]) } else if self.watches.iter().any(|w| w.background) { Some([24, 175, 128, 255]) } else { None };
            let mut tabs: Vec<(&str, &str, bool, Press, Option<Rgba>)> = vec![
                ("house", "Home", at_home && !self.book.open, if at_home { Press::Nothing } else { Press::Go("origin".into()) }, None),
                ("folder", "Files", self.book.open, Press::Book(workspace::Action::Open), files_dot),
            ];
            if !at_home || self.edit_mode {
                tabs.push(("pencil", if self.edit_mode { "Editing" } else { "Edit" }, self.edit_mode, Press::Edit, self.edit_mode.then_some(YOU)));
            }
            let mut x = tray.x0 + DOCK_PAD * d;
            for (icon, label, on, press, dot) in tabs {
                let lw = self.fonts.width(label, 12.5 * d);
                let tw = lw + 38.0 * d + if dot.is_some() { 10.0 * d } else { 0.0 };
                let r = Rect::new(x, mid - 13.0 * d, x + tw, mid + 13.0 * d);
                let over = r.contains(self.mouse);
                if on || over {
                    out.push(shape(RoundedRect::from_rect(r, 7.0 * d).to_path(0.1), Some(Paint::Solid(alpha(INK, if on { 0.09 } else { 0.05 }))), None));
                }
                let ink = if on || over { INK } else { alpha(INK, 0.6) };
                self.icon(&mut out, icon, Point::new(r.x0 + 17.0 * d, mid), 14.0 * d, ink);
                out.push(shape(Affine::translate((r.x0 + 29.0 * d, mid - 8.0 * d)) * self.fonts.layout_with(label, 12.5 * d, Face { weight: if on { 560.0 } else { 450.0 }, ..Face::SANS }), Some(Paint::Solid(ink)), None));
                if let Some(c) = dot {
                    out.push(shape(Circle::new((r.x1 - 11.0 * d, mid), 3.0 * d).to_path(0.1), Some(Paint::Solid(c)), None));
                }
                self.presses.push((r, press));
                x += tw + 2.0 * d;
            }
            // at the row's other end: fold or open (under an application), and where the work lands
            let mut right = tray.x1 - DOCK_PAD * d;
            if inline.is_none() {
                let r = Rect::new(right - 26.0 * d, mid - 13.0 * d, right, mid + 13.0 * d);
                if r.contains(self.mouse) {
                    out.push(shape(RoundedRect::from_rect(r, 7.0 * d).to_path(0.1), Some(Paint::Solid(alpha(INK, 0.08))), None));
                }
                self.icon(&mut out, if self.dock_goal() > 0.5 { "minimize-2" } else { "maximize-2" }, r.center(), 14.0 * d, if r.contains(self.mouse) { INK } else { alpha(INK, 0.6) });
                self.presses.push((r, Press::Fold));
                right = r.x0 - 8.0 * d;
            } else {
                right -= 8.0 * d;
            }
            let place = match &self.about {
                Some((_, about)) => format!("Answering: {}", about.chars().take(54).collect::<String>()),
                None if self.prompt.count() > 2 => format!("{} characters", buf.chars().count()),
                None if !self.attached.is_empty() => "Return to send with files".to_string(),
                None if at_home => String::new(),
                None => self.display_name(),
            };
            if right - x > 70.0 * d && !place.is_empty() {
                let place = self.fitted(&place, 12.0 * d, right - x - 16.0 * d);
                let pw = self.fonts.width(&place, 12.0 * d);
                self.text(&mut out, &place, Point::new(right - pw, mid - 7.5 * d), 12.0 * d, MUTED);
            }
            if open > 0.02 {
                let live = open > 0.9;
                let card = Rect::new(tray.x0 + DOCK_PAD * d, tab_y + tab_h + DOCK_GAP * d, tray.x1 - DOCK_PAD * d, tab_y + tab_h + DOCK_GAP * d + DOCK_CARD * d + grown);
                out.push(Cmd::PushClip(Rect::new(tray.x0, tab_y + tab_h, tray.x1, tray.y1 - (DOCK_PAD - 1.0) * d * open).to_path(0.1)));
                out.push(shape(RoundedRect::from_rect(card, 8.0 * d).to_path(0.1), Some(Paint::Solid([SURFACE[0], SURFACE[1], SURFACE[2], 255])), None));
                let mut hits: Vec<(Rect, Press)> = vec![];
                if extra > 0. {
                    self.file_panel(&mut out, &mut hits, card, d, false);
                }
                let (tx, ty) = (card.x0 + 18. * d, card.y0 + 14. * d + extra);
                let floor = ty + self.prompt.visible as f64 * pitch;
                self.prompt.area = Rect::new(tx, ty, card.x1 - 19. * d, floor);
                self.prompt.track = Rect::new(card.x1 - 13. * d, ty, card.x1 - 8. * d, floor);
                out.push(Cmd::PushClip(Rect::new(tx - 3. * d, ty - 2. * d, card.x1 - 16. * d, floor).to_path(0.1)));
                if buf.is_empty() {
                    let hint = if extra > 0. { "What would you like to do with these files?".to_string() } else { self.about.as_ref().and_then(|(id, _)| self.suggestions.iter().find(|s| s.id == *id)).and_then(|s| s.shape.as_ref()).and_then(|b| b["input"].as_str()).filter(|t| !t.is_empty()).unwrap_or(if at_home { "Tell Kitsune what you want to build…" } else { "What would you like to change?" }).to_string() };
                    self.text(&mut out, &hint, Point::new(tx + 4. * d, ty), size, MUTED);
                }
                let first = self.prompt.top.floor() as usize;
                let last = (self.prompt.top.ceil() as usize + self.prompt.visible).min(self.prompt.count());
                let (cursor, before) = self.prompt.cursor();
                let caret = if self.asking.is_some() { (self.time() * 2.) as i64 % 2 == 0 } else { inline.is_some() };
                for i in first..last {
                    let l = self.prompt.line(i);
                    let y = ty + (i as f64 - self.prompt.top) * pitch;
                    if self.sel_all && !l.is_empty() {
                        let sw = self.fonts.width(l, size);
                        out.push(shape(RoundedRect::from_rect(Rect::new(tx - 2. * d, y, tx + sw + 2. * d, y + size * 1.24), 4. * d).to_path(0.1), Some(Paint::Solid(alpha(YOU, 0.3))), None));
                    }
                    self.text(&mut out, l, Point::new(tx, y), size, INK);
                    if i == cursor && caret {
                        let x = tx + self.fonts.width(before, size);
                        out.push(shape(Line::new((x, y), (x, y + size * 1.2)).to_path(0.1), None, Some((Paint::Solid(INK), 1.5 * d))));
                    }
                }
                out.push(Cmd::PopClip);
                if self.prompt.max_scroll() > 0. {
                    let track = self.prompt.track;
                    let thumb = self.prompt.thumb();
                    let hover = track.inflate(6. * d, 0.).contains(self.mouse) || self.prompt.drag.is_some();
                    for (r, a) in [(track, 0.08), (thumb, if hover { 0.6 } else { 0.34 })] {
                        out.push(shape(RoundedRect::from_rect(r, 2.5 * d).to_path(0.1), Some(Paint::Solid(alpha(INK, a))), None));
                    }
                }
                // the lower edge of the card: what can be added, one step back if there is one, who builds, send
                let row = card.y1 - 22.0 * d;
                let square = |x: f64| Rect::new(x, row - 15.0 * d, x + 30.0 * d, row + 15.0 * d);
                let plus = square(card.x0 + 10.0 * d);
                out.push(shape(RoundedRect::from_rect(plus, 7.0 * d).to_path(0.1), Some(Paint::Solid(alpha(INK, if plus.contains(self.mouse) || self.menu == Some("plus") { 0.13 } else { 0.06 }))), None));
                self.icon(&mut out, "plus", plus.center(), 15.0 * d, INK);
                hits.push((plus, Press::Plus));
                if self.rev > self.rev_open {
                    let undo = square(plus.x1 + 6.0 * d);
                    out.push(shape(RoundedRect::from_rect(undo, 7.0 * d).to_path(0.1), Some(Paint::Solid(alpha(INK, if undo.contains(self.mouse) { 0.13 } else { 0.06 }))), None));
                    self.icon(&mut out, "undo-2", undo.center(), 15.0 * d, INK);
                    hits.push((undo, Press::Undo));
                }
                let send = square(card.x1 - 40.0 * d);
                let ready = !buf.trim().is_empty();
                out.push(shape(RoundedRect::from_rect(send, 7.0 * d).to_path(0.1), Some(Paint::Solid(if ready { INK } else { alpha(INK, 0.1) })), None));
                self.icon(&mut out, "arrow-up", send.center(), 16.0 * d, if ready { DARK } else { MUTED });
                hits.push((send, Press::Send));
                // Automatic selection is resolved on submit or when opening the menu.
                let choice = self.agent.clone().or_else(|| std::env::var("MEDIUM_AGENT").ok().filter(|s| matches!(s.as_str(), "codex" | "claude"))).or_else(|| self.preferred.clone());
                let auto = choice.is_none();
                let agent = choice.unwrap_or_default();
                let mut label = if auto { "auto".to_string() } else { agent.clone() };
                if let Some(c) = label.get_mut(0..1) {
                    c.make_ascii_uppercase();
                }
                let lw = self.fonts.width(&label, 13.0 * d);
                let who = Rect::new(send.x0 - lw - 64.0 * d, row - 15.0 * d, send.x0 - 8.0 * d, row + 15.0 * d);
                if who.contains(self.mouse) || self.menu == Some("agent") {
                    out.push(shape(RoundedRect::from_rect(who, 7.0 * d).to_path(0.1), Some(Paint::Solid(alpha(INK, 0.07))), None));
                }
                if auto { self.icon(&mut out, "sparkles", Point::new(who.x0 + 17.0 * d, row), 15.0 * d, INK) } else { agent_mark(&mut out, &agent, Point::new(who.x0 + 17.0 * d, row), 15.0 * d, INK) }
                self.text(&mut out, &label, Point::new(who.x0 + 30.0 * d, row - 8.5 * d), 13.0 * d, INK);
                self.icon(&mut out, "chevron-down", Point::new(who.x1 - 14.0 * d, row), 13.0 * d, MUTED);
                hits.push((who, Press::Agent));
                out.push(Cmd::PopClip);
                if live {
                    self.presses.extend(hits);
                }
                // the card's two menus: each row says what it does in a line of its own
                let rows: Vec<(&str, String, String, bool, bool, Press)> = match self.menu.filter(|_| live) {
                    Some("plus") => {
                        let mut r = vec![
                            ("paperclip", "Attach files…".to_string(), "Documents, spreadsheets, PDFs or pictures to build from".to_string(), false, true, Press::PlusDo("files")),
                        ];
                        if at_home {
                            r.push(("table", "Open a file as an app…".to_string(), "A spreadsheet or CSV becomes a working view at once".to_string(), false, true, Press::PlusDo("open")));
                        }
                        if !self.attached.is_empty() {
                            r.push(("trash-2", "Remove what is attached".to_string(), format!("{} attached", if self.attached.len() == 1 { "1 file".to_string() } else { format!("{} files", self.attached.len()) }), false, true, Press::PlusDo("clear")));
                        }
                        r
                    }
                    Some("agent") => {
                        let pick = medium_store::extra::auto_agent().map(|a| nice(&a)).unwrap_or_else(|| "none installed".into());
                        let times: Vec<String> = medium_store::extra::installed_agents().iter().filter_map(|a| medium_store::extra::usual_speed(a).map(|s| format!("{} {s} s", nice(a)))).collect();
                        let why = if times.len() > 1 { format!("The quicker one here · now {pick} ({})", times.join(", ")) } else { format!("Tries each, keeps the quicker · now {pick}") };
                        let mut r = vec![("sparkles", "Auto".to_string(), why, auto, true, Press::PickAgent(None))];
                        for (name, installed, _) in medium_store::extra::known_agents() {
                            let about = match (name, installed) { (_, false) => "Not installed on this machine", ("claude", _) => "Claude Code builds what you ask", _ => "Codex builds what you ask" };
                            r.push((name, nice(name), about.to_string(), !auto && agent == name, installed, Press::PickAgent(Some(name.to_string()))));
                        }
                        r
                    }
                    _ => vec![],
                };
                if !rows.is_empty() {
                    let is_agent = self.menu == Some("agent");
                    let anchor = if is_agent { who } else { plus };
                    menu_drawn = Some(self.menu_list(&mut menu_out, &mut menu_presses, rows, anchor, is_agent, is_agent, d));
                }
            }
        }
        // work in progress: one quiet line above the dock that always says what is happening now and how far
        // along it is, so a build never looks stuck; Stop is always there
        for (i, j) in self.jobs.iter().enumerate() {
            let d = u;
            let (stage, part) = self.stage(j);
            let secs = j.started.elapsed().as_secs();
            let clock = format!("{}:{:02}", secs / 60, secs % 60);
            let pw = (400.0 * d).min(w - 28.0 * d);
            let y1 = stack_top - 8.0 * d - JOB_ROW * i as f64 * d;
            let pill = Rect::new((w - pw) / 2.0, y1 - 36.0 * d, (w + pw) / 2.0, y1);
            let mid = (pill.y0 + pill.y1) / 2.0;
            out.push(Cmd::Shadow { rect: pill, radius: 10.0 * d, blur: 9.0 * d, color: [0, 0, 0, if self.light{22}else{75}] });
            out.push(shape(RoundedRect::from_rect(pill, 10.0 * d).to_path(0.1), Some(Paint::Solid(SURFACE)), Some((Paint::Solid(LINE), 1.0 * d))));
            agent_mark(&mut out, &j.agent, Point::new(pill.x0 + 20.0 * d, mid), 15.0 * d, INK);
            let stage=self.fitted(&stage,12.5*d,pw-152.*d);
            let sw = self.text(&mut out, &stage, Point::new(pill.x0 + 37.0 * d, mid - 8.0 * d), 12.5 * d, INK);
            self.icon(&mut out, if self.pill_open { "chevron-down" } else { "chevron-up" }, Point::new(pill.x0 + 47.0 * d + sw, mid), 12.0 * d, MUTED);
            // opened: what the agents are saying and running right now, as their command lines report it
            if self.pill_open && i == 0 {
                if self.live.0.elapsed() > Duration::from_millis(700) {
                    let mut lines=build_status::details(&self.build_feed,j.id);
                    if lines.is_empty(){
                        lines=live_lines(db_path().parent().unwrap_or(std::path::Path::new(".")), j.id);
                    }
                    if lines.is_empty() {
                        // nothing from the agent yet: what the engine and the agents have recorded for this request
                        let secs = j.started.elapsed().as_secs_f64();
                        lines = self.stream.iter().filter(|r| r.1 <= secs + 1.0 && r.2 != HUMAN).rev().take(6).map(|r| format!("{}: {}", nice(&r.2), r.5.split_whitespace().collect::<Vec<_>>().join(" "))).collect::<Vec<_>>().into_iter().rev().collect();
                    }
                    self.live = (Instant::now(), lines);
                }
                let rows = self.live.1.len().max(1) as f64;
                let grow = (70.0 * d).min((w - pw) / 2.0 - 8.0 * d).max(0.0);
                let panel = Rect::new(pill.x0 - grow, pill.y0 - 12.0 * d - rows * 17.0 * d - 44.0 * d, pill.x1 + grow, pill.y0 - 8.0 * d);
                out.push(Cmd::Shadow { rect: panel, radius: 12.0 * d, blur: 11.0 * d, color: [0, 0, 0, if self.light{24}else{90}] });
                out.push(shape(RoundedRect::from_rect(panel, 12.0 * d).to_path(0.1), Some(Paint::Solid(SURFACE)), Some((Paint::Solid(LINE), 1.0 * d))));
                self.text(&mut out, &format!("{} · live", nice(&j.agent)), Point::new(panel.x0 + 16.0 * d, panel.y0 + 12.0 * d), 11.5 * d, MUTED);
                let fit = ((panel.width() - 32.0 * d) / (6.35 * d)) as usize;
                if self.live.1.is_empty() {
                    self.text(&mut out, "Waiting for the agent's first words…", Point::new(panel.x0 + 16.0 * d, panel.y0 + 36.0 * d), 11.5 * d, MUTED);
                }
                for (k, line) in self.live.1.iter().enumerate() {
                    let ink = if line.starts_with('$') { alpha(YOU, 0.9) } else { alpha(INK, 0.8) };
                    self.mono(&mut out, &line.chars().take(fit).collect::<String>(), Point::new(panel.x0 + 16.0 * d, panel.y0 + 36.0 * d + k as f64 * 17.0 * d), 10.5 * d, ink);
                }
                self.presses.push((panel, Press::Nothing));
            }
            let stop = Rect::new(pill.x1 - 54.0 * d, pill.y0 + 5.0 * d, pill.x1 - 6.0 * d, pill.y1 - 5.0 * d);
            if stop.contains(self.mouse) {
                out.push(shape(RoundedRect::from_rect(stop, 7.0 * d).to_path(0.1), Some(Paint::Solid(alpha(INK, 0.08))), None));
            }
            self.text(&mut out, "Stop", Point::new(stop.x0 + 11.0 * d, mid - 7.5 * d), 12.0 * d, MUTED);
            let cw = self.fonts.width_with(&clock, 11.0 * d, Face::MONO);
            self.mono(&mut out, &clock, Point::new(stop.x0 - cw - 8.0 * d, mid - 6.5 * d), 11.0 * d, MUTED);
            // the bar: how far along, or a moving light when the length of the work is not known
            let track = Rect::new(pill.x0 + 37.0 * d, pill.y1 - 7.0 * d, stop.x0 - 8.0 * d, pill.y1 - 5.0 * d);
            out.push(shape(RoundedRect::from_rect(track, 1.0 * d).to_path(0.1), Some(Paint::Solid(alpha(INK, 0.1))), None));
            let lit = match part {
                Some(f) => Rect::new(track.x0, track.y0, track.x0 + track.width() * f.clamp(0.02, 1.0), track.y1),
                None => {
                    let t = (self.time() * 0.55).fract();
                    let x = track.x0 + (track.width() + 70.0 * d) * t - 70.0 * d;
                    Rect::new(x.max(track.x0), track.y0, (x + 70.0 * d).min(track.x1), track.y1)
                }
            };
            out.push(shape(RoundedRect::from_rect(lit, 1.0 * d).to_path(0.1), Some(Paint::Solid(YOU)), None));
            self.presses.push((pill, Press::PillToggle));
            self.presses.push((stop, Press::Stop(j.child.id() as i64)));
            if part.is_none() && !reduced {
                self.soon(33);
            }
        }
        // nothing the window puts near the bottom goes lower than this
        let floor = stack_top - 8.0 * u - if self.jobs.is_empty() { 0.0 } else { JOB_ROW * u };

        // a suggestion from an agent: a small card next to the part it is about, with that agent's cursor on
        // the part. One at a time, like a guide. The answers are the agent's own; the person can take one with
        // a click, say something else, or skip it.
        let showing = self.suggestions.iter().filter(|s| s.space == self.space).cloned().collect::<Vec<_>>();
        let which = if showing.is_empty() { 0 } else { self.sug_at % showing.len() };
        self.sug_card = None;
        // in an application the card would sit on something the person presses, so it waits folded as a chip
        // beside the bar until they open it
        let quiet = self.jobs.is_empty() && self.asking.is_none() && !self.onboard;
        let folded = quiet && !showing.is_empty() && self.fills_window() && !self.sug_open.as_ref().is_some_and(|s| s.is_empty() || *s == self.space);
        if let (true, Some(sug)) = (folded, showing.get(which)) {
            let col = hue(&sug.author);
            let label = if sug.author == "result" { "Next steps".to_string() } else if showing.len() == 1 { "1 suggestion".to_string() } else { format!("{} suggestions", showing.len()) };
            let cw = self.fonts.width(&label, 12.5 * d) + 46.0 * d;
            let chip_y=if w-cw-16.*d>(w+720.*u)/2.+8.*d {h-DOCK_INSET*u}else{floor};
            let chip = Rect::new(w - cw - 16.0 * d, chip_y-34.*d, w - 16.0 * d, chip_y);
            out.push(Cmd::Shadow { rect: chip, radius: 17.0 * d, blur: 9.0 * d, color: [0, 0, 0, if self.light{22}else{75}] });
            out.push(shape(RoundedRect::from_rect(chip, 17.0 * d).to_path(0.1), Some(Paint::Solid([SURFACE[0], SURFACE[1], SURFACE[2], 255])), Some((Paint::Solid(alpha(col, if chip.contains(self.mouse) { 0.9 } else { 0.55 })), 1.0 * d))));
            self.icon(&mut out, "sparkles", Point::new(chip.x0 + 18.0 * d, chip.center().y), 14.0 * d, col);
            self.text(&mut out, &label, Point::new(chip.x0 + 32.0 * d, chip.y0 + 9.5 * d), 12.5 * d, INK);
            self.presses.push((chip, Press::SuggestOpen));
        }
        // (it steps aside while a menu or a panel is open on that side of the window)
        let beside = self.menu.is_some() || self.drawer || self.team;
        if let Some(sug) = showing.get(which).filter(|_| quiet && !folded && !beside) {
            let body = sug.shape.clone().unwrap_or(J::Null);
            let col = hue(&sug.author);
            let cw = 304.0 * d;
            let size = 13.0 * d;
            let wrapped = self.fonts.wrap(body["text"].as_str().unwrap_or(""), size, Face::SANS, cw - 32.0 * d);
            let lines = wrapped.lines().count().max(1) as f64;
            let options: Vec<(String, String)> = body["options"].as_array().into_iter().flatten().map(|o| (o["label"].as_str().unwrap_or("").to_string(), o["ask"].as_str().unwrap_or("").to_string())).collect();
            let steps: Vec<String> = body["steps"].as_array().into_iter().flatten().filter_map(J::as_str).enumerate().map(|(i, t)| self.fonts.wrap(&format!("{}. {t}", i + 1), 12.0 * d, Face::SANS, cw - 32.0 * d)).collect();
            let steps_h: f64 = steps.iter().map(|t| t.lines().count().max(1) as f64 * 12.0 * d * 1.35 + 5.0 * d).sum::<f64>() + if steps.is_empty() { 0.0 } else { 6.0 * d };
            let fields: Vec<(String, String, String, bool)> = body["fields"].as_array().into_iter().flatten().map(|f| (f["name"].as_str().unwrap_or("").to_string(), f["label"].as_str().unwrap_or("").to_string(), f["hint"].as_str().unwrap_or("").to_string(), f["secret"].as_bool().unwrap_or(false))).collect();
            let takes_file: Vec<String> = body["fields"].as_array().into_iter().flatten().filter(|f| !f["secret"].as_bool().unwrap_or(false) && medium_store::board::takes_file(f)).filter_map(|f| f["name"].as_str().map(str::to_string)).collect();
            let ch = 44.0 * d + lines * size * 1.35 + 10.0 * d + steps_h + fields.len() as f64 * 56.0 * d + options.len() as f64 * 36.0 * d + 48.0 * d;
            let anchor = sug.entity.as_deref().and_then(screen_box);
            let card = match anchor {
                Some(a) => {
                    out.push(shape(RoundedRect::from_rect(a.inflate(5.0 * d, 5.0 * d), 10.0 * d).to_path(0.1), Some(Paint::Solid(alpha(col, 0.05))), Some((Paint::Solid(alpha(col, 0.7)), 1.3 * d))));
                    // near the part it is about, where it hides the least: every place it could go is weighed by
                    // how much of what is drawn it would cover, and covering its own part counts most of all
                    let marks: Vec<Rect> = (0..p.ids.len()).filter(|&e| matches!(p.kind(e), "text" | "icon" | "image" | "path" | "dots") && !p.hidden(e)).filter_map(|e| p.bounds(e)).map(|b| view.transform_rect_bbox(Rect::new(b[0], b[1], b[2], b[3]))).collect();
                    let (x_max, y_max) = ((w - 12.0 * d - cw).max(12.0 * d), (floor - ch).max(12.0 * d));
                    let beside = (a.y0 + 8.0 * d).clamp(12.0 * d, y_max);
                    let spots = [
                        (a.x1 + 18.0 * d, beside), (a.x0 - 18.0 * d - cw, beside), (a.x0, a.y1 + 14.0 * d), (a.x0, a.y0 - 14.0 * d - ch), (a.x1 - cw, a.y1 + 14.0 * d),
                        (x_max, y_max), (12.0 * d, y_max), (x_max, 12.0 * d), (12.0 * d, 12.0 * d), (a.x1 - cw - 16.0 * d, beside),
                    ];
                    let cover = |r: Rect, m: &Rect| r.intersect(*m).area();
                    // what the person presses or types into must stay in reach: a card over the application's own
                    // button is worse than one over a caption
                    let controls: Vec<Rect> = (0..p.ids.len()).filter(|&e| (p.acts(e) || p.edits[e]) && !p.hidden(e)).filter_map(|e| p.bounds(e)).map(|b| view.transform_rect_bbox(Rect::new(b[0], b[1], b[2], b[3]))).collect();
                    let mut best = (f64::INFINITY, Rect::ZERO);
                    for (n, (x, y)) in spots.into_iter().enumerate() {
                        let (x, y) = (x.clamp(12.0 * d, x_max), y.clamp(12.0 * d, y_max));
                        let r = Rect::new(x, y, x + cw, y + ch);
                        // the earlier places are nearer the part: a later one must hide clearly less to win
                        let cost = marks.iter().map(|m| cover(r, m)).sum::<f64>() + 3.0 * controls.iter().map(|c| cover(r, c)).sum::<f64>() + 4.0 * cover(r, &a) + n as f64 * 600.0 * d * d;
                        if cost < best.0 {
                            best = (cost, r);
                        }
                    }
                    best.1
                }
                None => Rect::new(w - cw - 20.0 * d, floor - ch, w - 20.0 * d, floor),
            };
            // the person can also take the card by its top and put it anywhere; it stays there for this suggestion
            let card = match self.sug_moved {
                Some((id, dx, dy)) if id == sug.id => {
                    let (x, y) = ((card.x0 + dx).clamp(4.0 * d, (w - cw - 4.0 * d).max(4.0 * d)), (card.y0 + dy).clamp(4.0 * d, (h - ch - 4.0 * d).max(4.0 * d)));
                    Rect::new(x, y, x + cw, y + ch)
                }
                _ => card,
            };
            self.sug_card = Some((sug.id, card));
            out.push(Cmd::Shadow { rect: card, radius: 16.0 * d, blur: 26.0 * d, color: [0, 0, 0, 110] });
            out.push(shape(RoundedRect::from_rect(card, 16.0 * d).to_path(0.1), Some(Paint::Solid([SURFACE[0], SURFACE[1], SURFACE[2], 255])), Some((Paint::Solid(alpha(col, 0.55)), 1.0 * d))));
            self.presses.push((card, Press::Nothing));
            // the agent's cursor, resting on the part
            if let Some(a) = anchor {
                let tip = Point::new(if card.x0 >= a.x1 { a.x1 - 14.0 * d } else { a.x0 + 14.0 * d }, a.y0 + 12.0 * d);
                let mut arrow = BezPath::new();
                for (i, (ax, ay)) in [(0.0, 0.0), (17.0, 7.0), (7.5, 10.0), (4.5, 19.0)].iter().enumerate() {
                    let q = (tip.x + ax * d, tip.y + ay * d);
                    if i == 0 { arrow.move_to(q) } else { arrow.line_to(q) }
                }
                arrow.close_path();
                out.push(shape(arrow, Some(Paint::Solid(col)), Some((Paint::Solid(DARK), 1.2 * d))));
            }
            let who = self.agent.clone().or_else(||self.preferred.clone()).unwrap_or_default();
            agent_mark(&mut out, &who, Point::new(card.x0 + 22.0 * d, card.y0 + 22.0 * d), 15.0 * d, INK);
            let count = if sug.author=="result" {"Result · Next steps".to_string()}else if showing.len() > 1 { format!("Suggestion · {} of {}", which + 1, showing.len()) } else { "Suggestion".to_string() };
            self.text(&mut out, &count, Point::new(card.x0 + 38.0 * d, card.y0 + 14.0 * d), 11.5 * d, MUTED);
            let skip = Rect::new(card.x1 - 34.0 * d, card.y0 + 8.0 * d, card.x1 - 8.0 * d, card.y0 + 34.0 * d);
            if skip.contains(self.mouse) {
                out.push(shape(RoundedRect::from_rect(skip, 13.0 * d).to_path(0.1), Some(Paint::Solid(alpha(INK, 0.08))), None));
            }
            self.icon(&mut out, "x", skip.center(), 14.0 * d, MUTED);
            self.presses.push((skip, Press::SuggestSkip(sug.id)));
            // more than one: arrows step back and forward through them, so it is plain there are others and
            // that looking at the next one starts nothing
            if showing.len() > 1 {
                let fwd = Rect::new(skip.x0 - 30.0 * d, card.y0 + 9.0 * d, skip.x0 - 6.0 * d, card.y0 + 33.0 * d);
                let back = Rect::new(fwd.x0 - 28.0 * d, fwd.y0, fwd.x0 - 4.0 * d, fwd.y1);
                for (r, icon, press) in [(back, "chevron-left", Press::SuggestPrev), (fwd, "chevron-right", Press::SuggestNext)] {
                    out.push(shape(RoundedRect::from_rect(r, 12.0 * d).to_path(0.1), Some(Paint::Solid(alpha(INK, if r.contains(self.mouse) { 0.16 } else { 0.07 }))), None));
                    self.icon(&mut out, icon, r.center(), 13.0 * d, INK);
                    self.presses.push((r, press));
                }
            }
            out.push(shape(Affine::translate((card.x0 + 16.0 * d, card.y0 + 42.0 * d)) * self.fonts.layout(&wrapped, size), Some(Paint::Solid(INK)), None));
            let mut y = card.y0 + 44.0 * d + lines * size * 1.35 + 10.0 * d;
            // what to do elsewhere first, in the agent's words
            for t in &steps {
                out.push(shape(Affine::translate((card.x0 + 16.0 * d, y)) * self.fonts.layout(t, 12.0 * d), Some(Paint::Solid(alpha(INK, 0.72))), None));
                y += t.lines().count().max(1) as f64 * 12.0 * d * 1.35 + 5.0 * d;
            }
            if !steps.is_empty() {
                y += 6.0 * d;
            }
            // the inputs this step needs, chosen by the agent; a secret shows as dots
            for (name, label, hint, secret) in &fields {
                let key = (sug.id, name.clone());
                let on = self.sug_focus.as_ref() == Some(&key);
                self.text(&mut out, label, Point::new(card.x0 + 16.0 * d, y), 11.0 * d, MUTED);
                let b = Rect::new(card.x0 + 14.0 * d, y + 17.0 * d, card.x1 - 14.0 * d, y + 47.0 * d);
                let typed = self.sug_vals.get(&key).cloned().unwrap_or_default();
                // an input that takes a file says so: a dashed edge that lights up while a file is held over
                // the window, a button that opens the chooser, and the file's name once it is in
                let file = takes_file.contains(name);
                let held = file && typed.trim().starts_with('/') && std::path::Path::new(typed.trim()).is_file();
                let edge = if on || (file && self.file_over) { alpha(col, 0.9) } else { alpha(INK, if b.contains(self.mouse) { 0.3 } else if file { 0.26 } else { 0.16 }) };
                out.push(Cmd::Draw(medium_render::Item { source: String::new(), path: RoundedRect::from_rect(b, 8.0 * d).to_path(0.1), fill: Some(Paint::Solid(alpha(if file && self.file_over { col } else { INK }, if file && self.file_over { 0.1 } else { 0.04 }))), stroke: Some((Paint::Solid(edge), 1.0 * d)), dash: if file && !on && !held { 4.0 * d } else { 0.0 }, bounds: b }));
                let room = b.width() - if file || *secret { 52.0 } else { 24.0 } * d;
                if file {
                    let how = "drop, paste or choose";
                    let hw = self.fonts.width(how, 10.5 * d);
                    self.text(&mut out, how, Point::new(b.x1 - hw - 2.0 * d, y + 0.5 * d), 10.5 * d, alpha(INK, 0.38));
                }
                let fit = (room / (7.0 * d)) as usize;
                let shown: String = if *secret { "•".repeat(typed.chars().count().min(fit)) } else if held && !on { self.fitted(std::path::Path::new(typed.trim()).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default().as_str(), 12.5 * d, room - 20.0 * d) } else { typed.chars().rev().take(fit).collect::<Vec<_>>().into_iter().rev().collect() };
                let lead = if held && !on {
                    self.icon(&mut out, "file-text", Point::new(b.x0 + 19.0 * d, b.center().y), 14.0 * d, col);
                    20.0 * d
                } else {
                    0.0
                };
                let end = if typed.is_empty() {
                    if !on {
                        let hint = if file && self.file_over { "Drop it here" } else if hint.is_empty() && file { "A file, a link or a path" } else { hint.as_str() };
                        self.text(&mut out, &self.fitted(hint, 12.5 * d, room), Point::new(b.x0 + 12.0 * d, b.y0 + 7.0 * d), 12.5 * d, alpha(INK, 0.35));
                    }
                    0.0
                } else {
                    self.text(&mut out, &shown, Point::new(b.x0 + 12.0 * d + lead, b.y0 + 7.0 * d), 12.5 * d, INK)
                };
                if on && (self.time() * 1.6).fract() < 0.6 {
                    out.push(shape(Rect::new(b.x0 + 13.0 * d + end, b.y0 + 7.0 * d, b.x0 + 14.2 * d + end, b.y1 - 7.0 * d).to_path(0.1), Some(Paint::Solid(INK)), None));
                }
                if *secret {
                    self.icon(&mut out, "lock", Point::new(b.x1 - 16.0 * d, b.center().y), 13.0 * d, MUTED);
                }
                if on {
                    self.soon(100);
                }
                self.presses.push((b, Press::SuggestField(sug.id, name.clone())));
                if file {
                    let pick = Rect::new(b.x1 - 30.0 * d, b.y0 + 3.0 * d, b.x1 - 3.0 * d, b.y1 - 3.0 * d);
                    let over = pick.contains(self.mouse);
                    out.push(shape(RoundedRect::from_rect(pick, 6.0 * d).to_path(0.1), Some(Paint::Solid(alpha(INK, if over { 0.16 } else { 0.07 }))), None));
                    self.icon(&mut out, "folder-open", pick.center(), 14.0 * d, if over { INK } else { MUTED });
                    self.presses.push((pick, Press::SuggestChoose(sug.id, name.clone())));
                }
                y += 56.0 * d;
            }
            for (i, (label, ask)) in options.iter().enumerate() {
                let b = Rect::new(card.x0 + 14.0 * d, y, card.x1 - 14.0 * d, y + 30.0 * d);
                let over = b.contains(self.mouse);
                let (fill, ink) = if i == 0 { (alpha(INK, if over { 1.0 } else { 0.92 }), DARK) } else { (alpha(INK, if over { 0.12 } else { 0.07 }), INK) };
                out.push(shape(RoundedRect::from_rect(b, 9.0 * d).to_path(0.1), Some(Paint::Solid(fill)), None));
                let lw = self.fonts.width(label, 12.5 * d);
                self.text(&mut out, label, Point::new(b.center().x - lw / 2.0, b.y0 + 7.0 * d), 12.5 * d, ink);
                self.presses.push((b, Press::Suggest(sug.id, ask.clone())));
                y += 36.0 * d;
            }
            // their own words instead
            let field = Rect::new(card.x0 + 14.0 * d, y + 2.0 * d, card.x1 - 14.0 * d, y + 34.0 * d);
            out.push(shape(RoundedRect::from_rect(field, 9.0 * d).to_path(0.1), Some(Paint::Solid(alpha(INK, if field.contains(self.mouse) { 0.07 } else { 0.03 }))), Some((Paint::Solid(alpha(INK, 0.16)), 1.0 * d))));
            let hint = body["input"].as_str().filter(|t| !t.is_empty()).unwrap_or("Something else…");
            self.text(&mut out, &self.fitted(hint, 12.5 * d, field.width() - 24.0 * d), Point::new(field.x0 + 12.0 * d, field.y0 + 8.0 * d), 12.5 * d, MUTED);
            self.presses.push((field, Press::SuggestOther(sug.id)));
        }

        // a worker asking to run: what it wants, and the person's two answers. One question at a time, in a row of
        // its own between the kitsune and the space, and beside the Activity panel when that is open.
        if let Some((space, worker, what)) = self.asking_workers.first().cloned() {
            let more = self.asking_workers.len();
            let d = self.chrome();
            let size = 12.5 * d;
            let right = if self.drawer { w - 356.0 * d } else { w - 16.0 * d };
            let count = if more > 1 { format!("1 of {more}") } else { String::new() };
            let count_w = if more > 1 { self.fonts.width(&count, 11.5 * d) + 12.0 * d } else { 0.0 };
            let rest = 186.0 * d + count_w;
            let what = self.fitted(&what, size, (right - 16.0 * d - rest).max(60.0 * d));
            let cw = self.fonts.width(&what, size) + rest;
            // on the home page it shares the line with Settings, unless notices about waiting work are there already
            let notices = !self.proposals.is_empty() || self.record_notice || !self.company_priority.is_null() || self.workflow_summary.label.is_some();
            let top = if !self.at_ease() { (CROWN + 5.0) * d } else if notices { 44.0 * d } else { 10.0 * d };
            // clear of Settings, which shares the line on the home page
            let limit = if self.at_ease() && !self.drawer { w - 126.0 * d } else { right };
            let x = ((w - cw) / 2.0).min(limit - cw).max(16.0 * d);
            let card = Rect::new(x, top, x + cw, top + 40.0 * d);
            out.push(shape(RoundedRect::from_rect(card, 12.0 * d).to_path(0.1), Some(Paint::Solid([SURFACE[0], SURFACE[1], SURFACE[2], 255])), Some((Paint::Solid(alpha(INK, 0.14)), 1.0 * d))));
            self.presses.push((card, Press::Nothing));
            out.push(shape(Circle::new((card.x0 + 16.0 * d, card.center().y), 3.5 * d).to_path(0.1), Some(Paint::Solid(WARN)), None));
            self.text(&mut out, &what, Point::new(card.x0 + 28.0 * d, card.y0 + 12.0 * d), size, INK);
            let deny = Rect::new(card.x1 - 64.0 * d, card.y0 + 6.0 * d, card.x1 - 6.0 * d, card.y1 - 6.0 * d);
            let allow = Rect::new(deny.x0 - 68.0 * d, deny.y0, deny.x0 - 6.0 * d, deny.y1);
            if more > 1 {
                self.text(&mut out, &count, Point::new(allow.x0 - count_w, card.y0 + 12.5 * d), 11.5 * d, MUTED);
            }
            for (b, label, main) in [(allow, "Allow", true), (deny, "Deny", false)] {
                let over = b.contains(self.mouse);
                let (fill, ink) = if main { (alpha(INK, if over { 1.0 } else { 0.9 }), DARK) } else { (alpha(INK, if over { 0.12 } else { 0.06 }), INK) };
                out.push(shape(RoundedRect::from_rect(b, 8.0 * d).to_path(0.1), Some(Paint::Solid(fill)), None));
                self.text(&mut out, label, Point::new(b.center().x - self.fonts.width(label, 12.0 * d) / 2.0, b.y0 + 6.5 * d), 12.0 * d, ink);
            }
            self.presses.push((allow, Press::Worker(space.clone(), worker.clone(), true)));
            self.presses.push((deny, Press::Worker(space, worker, false)));
        }

        // who is working, quietly: one line per agent under the status, its newest intent, nothing else
        let working: Vec<(String, String, f64)> = {
            let mut seen: Vec<(String, String, f64)> = vec![];
            // (edit mode only: the finished application has nothing of the engine's written over it)
            for r in self.stream.iter().rev().filter(|r| self.edit_mode && r.1 < 25.0 && r.2 != HUMAN && r.2 != "data" && r.2 != "planner" && r.2 != "engine" && r.2 != "guide") {
                if !seen.iter().any(|s| s.0 == r.2) {
                    let intent = self.stream.iter().rev().find(|x| x.2 == r.2 && matches!(x.3.as_str(), "intent" | "says")).map(|x| x.5.clone()).unwrap_or_default();
                    seen.push((r.2.clone(), intent, r.1));
                }
            }
            seen.into_iter().take(5).collect()
        };
        // below whatever pills are showing: "Needs you" at 18, running requests from 48, 30 apart
        let top = 52.0 * d;
        for (i, (who, intent, _)) in working.iter().enumerate() {
            let y = top + i as f64 * 20.0 * d;
            let line: String = plain(intent);
            let lw = self.fonts.width(&line, 12.0 * d);
            let nw = self.fonts.width_with(who, 12.0 * d, Face { weight: 560.0, ..Face::SANS });
            let x = w - 16.0 * d - lw - nw - 22.0 * d;
            out.push(shape(Circle::new((x + 3.0 * d, y + 7.5 * d), 3.0 * d).to_path(0.1), Some(Paint::Solid(hue(who))), None));
            out.push(shape(Affine::translate((x + 12.0 * d, y)) * self.fonts.layout_with(&nice(who), 12.0 * d, Face { weight: 560.0, ..Face::SANS }), Some(Paint::Solid(INK)), None));
            self.text(&mut out, &line, Point::new(x + 20.0 * d + nw, y), 12.0 * d, MUTED);
        }


        // activity, on demand (A or Settings): a quiet card under Settings with one line on what is running and
        // every step the agents took, newest first. A click outside closes it.
        if self.drawer {
            let dw = (340.0 * d).min(w - 32.0 * d);
            let panel = Rect::new(w - 16.0 * d - dw, 48.0 * d, w - 16.0 * d, (floor.max(h * 0.5)).min(h - 16.0 * d));
            out.push(Cmd::Shadow { rect: panel + vello::kurbo::Vec2::new(0.0, 3.0 * d), radius: 12.0 * d, blur: 26.0 * d, color: [0, 0, 0, 120] });
            out.push(shape(RoundedRect::from_rect(panel, 12.0 * d).to_path(0.1), Some(Paint::Solid([SURFACE[0], SURFACE[1], SURFACE[2], 255])), Some((Paint::Solid(alpha(INK, 0.14)), 1.0 * d))));
            self.presses.push((panel, Press::Nothing));
            side.push(panel);
            let x = panel.x0 + 18.0 * d;
            out.push(shape(Affine::translate((x, panel.y0 + 15.0 * d)) * self.fonts.layout_with("Activity", 13.5 * d, Face { weight: 600.0, ..Face::SANS }), Some(Paint::Solid(INK)), None));
            let close = Rect::new(panel.x1 - 38.0 * d, panel.y0 + 8.0 * d, panel.x1 - 8.0 * d, panel.y0 + 38.0 * d);
            if close.contains(self.mouse) {
                out.push(shape(RoundedRect::from_rect(close, 7.0 * d).to_path(0.1), Some(Paint::Solid(alpha(INK, 0.08))), None));
            }
            self.icon(&mut out, "x", close.center(), 14.0 * d, MUTED);
            self.presses.push((close, Press::Activity));
            // one line on the machine: what runs, what waits, and a word only when something is not normal
            let b = &self.budget;
            let mut y = panel.y0 + 44.0 * d;
            if b.is_object() {
                let cpu = b["cpu_percent"].as_u64().map_or(String::new(), |v| format!("  ·  CPU {v}%"));
                let mem = b["estimated_available_mib"].as_u64().map_or(String::new(), |v| format!("  ·  {:.1} GiB free", v as f64 / 1024.));
                let line = format!("{} running  ·  {} queued{cpu}{mem}", b["active"], b["queued"]);
                self.text(&mut out, &self.fitted(&line, 11.5 * d, dw - 36.0 * d), Point::new(x, y), 11.5 * d, MUTED);
                y += 18.0 * d;
                let state = b["reason"].as_str().unwrap_or("");
                if !state.is_empty() && state != "Normal" {
                    let disk = b["free_disk_mib"].as_u64().map_or(String::new(), |v| format!("  ·  {} GiB on disk", v / 1024));
                    self.text(&mut out, &self.fitted(&format!("{state}  ·  limit {}{disk}", b["limit"]), 11.5 * d, dw - 36.0 * d), Point::new(x, y), 11.5 * d, WARN);
                    y += 18.0 * d;
                }
            }
            y += 6.0 * d;
            out.push(shape(Line::new((panel.x0, y), (panel.x1, y)).to_path(0.1), None, Some((Paint::Solid(alpha(INK, 0.1)), 1.0 * d))));
            // the engine's own tally sits at the foot, small
            let built: Vec<&str> = self.stream.iter().filter(|r| r.3 == "built").map(|r| r.5.as_str()).collect();
            let objects: usize = built.iter().filter_map(|t| t.strip_prefix('+')).filter_map(|t| t.split(' ').next()).filter_map(|n| n.parse::<usize>().ok()).sum();
            let engine_ms: f64 = built.iter().filter_map(|t| t.rsplit(" · ").next()).filter_map(|m| m.trim_end_matches(" ms").parse::<f64>().ok()).sum();
            let foot = panel.y1 - 30.0 * d;
            out.push(Cmd::PushClip(Rect::new(panel.x0, y, panel.x1, foot).to_path(0.1)));
            y += 6.0 * d;
            if self.stream.is_empty() {
                self.text(&mut out, "Nothing yet. What the agents do shows up here.", Point::new(x, y + 10.0 * d), 12.0 * d, MUTED);
            }
            for (_, ago, who, kind, at, line) in self.stream.iter().rev() {
                if y > foot {
                    break;
                }
                // the dot says how it went; the words stay one quiet colour
                let dot = match kind.as_str() {
                    "refused" => theme_in(&self.world, &self.space, "coral", "#ff8a7a"),
                    "met" | "done" => GOOD,
                    "need" | "proposed" => WARN,
                    _ => alpha(INK, 0.28),
                };
                let wrapped = self.fonts.wrap(line, 12.0 * d, Face::SANS, dw - 58.0 * d);
                let lines = wrapped.lines().count().clamp(1, 2);
                let row_h = 30.0 * d + lines as f64 * 16.0 * d;
                let row = Rect::new(panel.x0 + 6.0 * d, y, panel.x1 - 6.0 * d, y + row_h - 4.0 * d);
                let goes = at != &self.space && self.world.spaces.contains_key(at.as_str());
                if goes && row.contains(self.mouse) {
                    out.push(shape(RoundedRect::from_rect(row, 8.0 * d).to_path(0.1), Some(Paint::Solid(alpha(INK, 0.06))), None));
                }
                out.push(shape(Circle::new((x + 3.0 * d, y + 14.0 * d), 3.0 * d).to_path(0.1), Some(Paint::Solid(dot)), None));
                out.push(shape(Affine::translate((x + 16.0 * d, y + 6.0 * d)) * self.fonts.layout_with(&nice(who), 12.0 * d, Face { weight: 560.0, ..Face::SANS }), Some(Paint::Solid(INK)), None));
                let age = if *ago < 60.0 { format!("{:.0}s", ago) } else if *ago < 3600.0 { format!("{:.0}m", ago / 60.0) } else { format!("{:.0}h", ago / 3600.0) };
                let aw = self.fonts.width(&age, 11.0 * d);
                self.text(&mut out, &age, Point::new(panel.x1 - 18.0 * d - aw, y + 7.0 * d), 11.0 * d, MUTED);
                let body: String = wrapped.lines().take(2).collect::<Vec<_>>().join("\n");
                out.push(shape(Affine::translate((x + 16.0 * d, y + 24.0 * d)) * self.fonts.layout(&body, 12.0 * d), Some(Paint::Solid(alpha(INK, 0.62))), None));
                if goes && y + row_h < foot {
                    self.presses.push((row, Press::Go(at.to_string())));
                }
                y += row_h;
            }
            out.push(Cmd::PopClip);
            out.push(shape(Line::new((panel.x0, foot), (panel.x1, foot)).to_path(0.1), None, Some((Paint::Solid(alpha(INK, 0.1)), 1.0 * d))));
            self.mono(&mut out, &format!("{objects} objects · {} batches · {:.0} ms engine", built.len(), engine_ms.abs()), Point::new(x, foot + 9.0 * d), 10.0 * d, MUTED);
        }

        // a live picture of where the work is happening, when that is not where the person is looking
        // (the engine's own housekeeping is not an agent at work, and the composer is never covered)
        let elsewhere = self.stream.iter().rev().filter(|_| self.asking.is_none()).find(|r| r.1 < 30.0 && r.2 != HUMAN && r.2 != "engine" && r.2 != "guide" && r.2 != "result" && self.finished.get(r.4.as_str()).is_none_or(|last| r.0 > *last) && r.4 != self.space && r.4 != "origin" && self.world.spaces.contains_key(r.4.as_str())).map(|r| (r.2.clone(), r.4.clone()));
        match elsewhere {
            Some((who, at)) => {
                if !self.pip.as_ref().is_some_and(|(s, r, _)| *s == at && *r == self.rev) {
                    let cmds = medium_render::commands(&self.world, &at, self.time(), &self.fonts, 0).unwrap_or_default();
                    self.pip = Some((at.clone(), self.rev, cmds));
                }
                let (pw, ph) = (340.0 * d, 204.0 * d);
                let right = if self.drawer { w - 376.0 * d } else { w - 16.0 * d };
                let frame = Rect::new(right - pw, floor - ph, right, floor);
                out.push(shape(RoundedRect::from_rect(frame, 12.0 * d).to_path(0.1), Some(Paint::Solid(bg)), Some((Paint::Solid(alpha(hue(&who), 0.7)), 1.2 * d))));
                let fit = Affine::translate((frame.x0, frame.y0)) * Affine::scale(pw / FRAME.0);
                out.push(Cmd::PushClip(RoundedRect::from_rect(frame, 12.0 * d).to_path(0.1)));
                for c in self.pip.iter().flat_map(|p| p.2.iter()) {
                    if let Cmd::Draw(i) = c {
                        let mut i = i.clone();
                        i.path = fit * i.path;
                        i.bounds = fit.transform_rect_bbox(i.bounds);
                        if let Some((_, sw)) = &mut i.stroke {
                            *sw *= pw / FRAME.0;
                        }
                        i.source.clear();
                        out.push(Cmd::Draw(i));
                    }
                }
                out.push(Cmd::PopClip);
                let label = format!("{} is working in {at} — click to go there", nice(&who));
                let lw = self.fonts.width(&label, 11.5 * d);
                self.text(&mut out, &label, Point::new(frame.x1 - lw, frame.y0 - 20.0 * d), 11.5 * d, hue(&who));
                self.presses.push((frame, Press::Go(at)));
            }
            None => self.pip = None,
        }

        // the kitsune: on the home screen it is the page's mark; above an application it is small, at the top
        // centre, and leads home
        if !self.at_ease() {
            let c = Point::new(w / 2.0, CROWN * u / 2.0 + 2.0 * u);
            let r = Rect::from_center_size(c, (44.0 * u, 38.0 * u));
            if !at_home {
                if r.contains(self.mouse) {
                    out.push(shape(RoundedRect::from_rect(r, 9.0 * u).to_path(0.1), Some(Paint::Solid(alpha(INK, 0.07))), None));
                }
                self.presses.push((r, Press::Go("origin".into())));
            }
            fox_spot = Some((c, 30.0 * u));
        } else if let Some(r) = screen_box("kit_logo").filter(|r| r.y1 > 0.0 && r.y0 < h) {
            fox_spot = Some((r.center(), r.height()));
        }
        if let (Some((c, size)), None) = (fox_spot, self.splash) {
            self.fox.draw(&mut out, c, size, INK);
        }
        self.fox_shown = fox_spot.is_some();
        // Settings, top right on every screen: everything that is not asked for many times a day lives in
        // its menu, each row with a line saying what it does. What needs the person shows beside it.
        {
            let d = u;
            let lw = self.fonts.width("Settings", 12.5 * d);
            let right = w - 16.0 * d;
            let r = Rect::new(right - lw - 42.0 * d, 11.0 * d, right, 39.0 * d);
            let on = self.menu == Some("settings");
            out.push(shape(RoundedRect::from_rect(r, 8.0 * d).to_path(0.1), Some(Paint::Solid(if on || r.contains(self.mouse) { lift(SURFACE, INK, 0.08) } else { SURFACE })), Some((Paint::Solid(LINE), 1.0 * d))));
            self.icon(&mut out, "settings", Point::new(r.x0 + 17.0 * d, r.center().y), 14.0 * d, INK);
            self.text(&mut out, "Settings", Point::new(r.x0 + 30.0 * d, r.y0 + 6.0 * d), 12.5 * d, INK);
            if self.record_notice || !self.company_priority.is_null() || self.workflow_summary.label.is_some() {
                out.push(shape(Circle::new((r.x1 - 3.0 * d, r.y0 + 3.0 * d), 3.5 * d).to_path(0.1), Some(Paint::Solid(GOOD)), None));
            }
            self.presses.push((r, Press::Settings));
            // on the home screen, the company beside it: its page once there is one, its records until then
            let mut left = r.x0 - 8.0 * d;
            if at_home {
                let cw = self.fonts.width("Company", 12.5 * d);
                let b = Rect::new(left - cw - 42.0 * d, r.y0, left, r.y1);
                out.push(shape(RoundedRect::from_rect(b, 8.0 * d).to_path(0.1), Some(Paint::Solid(if b.contains(self.mouse) { lift(SURFACE, INK, 0.08) } else { SURFACE })), Some((Paint::Solid(LINE), 1.0 * d))));
                self.icon(&mut out, "building-2", Point::new(b.x0 + 17.0 * d, b.center().y), 14.0 * d, INK);
                self.text(&mut out, "Company", Point::new(b.x0 + 30.0 * d, b.y0 + 6.0 * d), 12.5 * d, INK);
                self.presses.push((b, if self.world.spaces.contains_key("company") { Press::Go("company".into()) } else { Press::Company(company::Action::Open) }));
                left = b.x0 - 8.0 * d;
            }
            let waiting = self.proposals.len();
            if waiting > 0 {
                let _ = self.pill(&mut out, &format!("Needs you · {waiting} proposal{}", if waiting == 1 { "" } else { "s" }), left, 13.0 * d, WARN, d);
            } else if (at_home || matches!(self.space.as_str(),"company_pipeline"|"company_invoices"))
                && self.desk.is_none() && self.splash.is_none() {
                if self.record_notice {
                    let hit=self.pill(&mut out,"Review pending changes",left,13.*d,WARN,d);
                    self.presses.push((hit,Press::Company(company::Action::Pending)));
                }else{
                let mut right=left;
                if let Some(count)=self.company_priority["count"].as_u64(){
                    let hit=self.pill(&mut out,&format!("Review work · {count}"),left,13.*d,WARN,d);
                    right=hit.x0-8.*d;
                    self.presses.push((hit,Press::Company(company::Action::Live("priority"))));
                }
                if let Some(label)=self.workflow_summary.label.as_deref().filter(|_|at_home && right>210.*d){
                    let text=self.fitted(label,11.5*d,(right-105.*d).min(262.*d));
                    let hit=self.pill(&mut out,&text,right,13.*d,WARN,d);
                    self.presses.push((hit,Press::Company(company::Action::Outstanding)));
                }
                }
            }
            if on {
                let mut rows: Vec<(&str, String, String, bool, bool, Press)> = vec![
                    ("folder-open", "Company records".to_string(), if self.record_notice { "New records have arrived".to_string() } else { "Clients, deals and live work".to_string() }, false, true, Press::Company(company::Action::Open)),
                    ("activity", "Activity".to_string(), "What the agents are doing  ·  A".to_string(), self.drawer, true, Press::Activity),
                ];
                if !at_home && self.space != "company" && self.world.spaces.contains_key("company") {
                    rows.insert(0, ("building-2", "Company".to_string(), "Apps, people, records and staff".to_string(), false, true, Press::Go("company".into())));
                }
                if !self.staff.is_empty() {
                    rows.push(("users", "Staff".to_string(), "AI workers that start themselves".to_string(), self.team, true, Press::Team));
                }
                if !at_home {
                    rows.push(("share-2", "Share this app".to_string(), "GitHub, a file or a picture".to_string(), false, true, Press::ShareApp(self.space.clone())));
                }
                // (inside an application the dock has an Edit tab; the home screen is not for reshaping)
                if !at_home || self.edit_mode {
                    rows.push(("pencil", "Edit mode".to_string(), "Select and reshape parts  ·  E".to_string(), self.edit_mode, true, Press::Edit));
                }
                rows.push(("undo-2", "Undo".to_string(), "Take back the last change  ·  ⌘Z".to_string(), false, self.rev > 0, Press::Undo));
                rows.push((if self.light { "moon" } else { "sun" }, if self.light { "Dark theme".to_string() } else { "Light theme".to_string() }, "Switch how the window looks".to_string(), false, true, Press::Theme));
                rows.push(("bot", "AI agent".to_string(), "Choose who builds: Codex or Claude".to_string(), false, true, Press::Onboard));
                menu_drawn = Some(self.menu_list(&mut menu_out, &mut menu_presses, rows, r, true, false, d));
            }
        }
        // on the home screen an application's card shows a bin while the pointer is on it; deleting asks once
        if self.space == "origin" && self.asking.is_none() && self.deleting.is_none() && !self.onboard {
            let cards: Vec<(String, Rect)> = self.world.space("origin").into_iter().flatten().filter(|(id, n)| n["in"] == "apps" && id.ends_with("_card")).filter_map(|(id, _)| Some((id.trim_end_matches("_card").to_string(), screen_box(id)?))).collect();
            if let Some((space, r)) = cards.into_iter().find(|(space, r)| r.contains(self.mouse) && self.world.spaces.contains_key(space.as_str())) {
                let k = r.width() / 236.0;
                let b = Rect::new(r.x1 - 44.0 * k, r.y0 + 16.0 * k, r.x1 - 16.0 * k, r.y0 + 44.0 * k);
                out.push(shape(RoundedRect::from_rect(b, 8.0 * k).to_path(0.1), Some(Paint::Solid(alpha(bg, if b.contains(self.mouse) { 0.95 } else { 0.75 }))), Some((Paint::Solid(LINE), 1.0 * d))));
                self.icon(&mut out, "trash-2", b.center(), 15.0 * k, if b.contains(self.mouse) { theme_in(&self.world, &self.space, "coral", "#ff8a7a") } else { INK });
                // beside the bin: the application as one file to give to someone else
                let sh = Rect::new(b.x0 - 34.0 * k, b.y0, b.x0 - 6.0 * k, b.y1);
                out.push(shape(RoundedRect::from_rect(sh, 8.0 * k).to_path(0.1), Some(Paint::Solid(alpha(bg, if sh.contains(self.mouse) { 0.95 } else { 0.75 }))), Some((Paint::Solid(LINE), 1.0 * d))));
                self.icon(&mut out, "share-2", sh.center(), 15.0 * k, INK);
                self.presses.push((sh, Press::ShareApp(space.clone())));
                self.presses.push((b, Press::DeleteApp(space)));
            }
        }
        // the staff panel: who works here on their own, on what, and what each last did
        if self.team && !self.staff.is_empty() {
            let rh = 58.0 * d;
            // the records the company's applications hold in common, on one line
            let held = medium_store::extra::company_records(&self.world).iter().map(|r| format!("{} ({})", r.0.replace('_', " "), r.3)).collect::<Vec<_>>().join(" · ");
            let extra = if held.is_empty() { 0.0 } else { 22.0 * d };
            let (pw, ph) = (380.0 * d, 54.0 * d + self.staff.len().min(7) as f64 * rh + 46.0 * d + extra);
            let panel = Rect::new((w - pw) / 2.0, floor - ph, (w + pw) / 2.0, floor);
            out.push(Cmd::Shadow { rect: panel, radius: 12.0 * d, blur: 26.0 * d, color: [0, 0, 0, 120] });
            out.push(shape(RoundedRect::from_rect(panel, 12.0 * d).to_path(0.1), Some(Paint::Solid([SURFACE[0], SURFACE[1], SURFACE[2], 255])), Some((Paint::Solid(alpha(INK, 0.14)), 1.0 * d))));
            self.presses.push((panel, Press::Nothing));
            side.push(panel);
            out.push(shape(Affine::translate((panel.x0 + 20.0 * d, panel.y0 + 18.0 * d)) * self.fonts.layout_with("Staff", 15.0 * d, Face { weight: 600.0, ..Face::SANS }), Some(Paint::Solid(INK)), None));
            let sub = "They start on their own, and ask once first.";
            self.text(&mut out, &self.fitted(sub, 11.0 * d, pw - 110.0 * d), Point::new(panel.x0 + 72.0 * d, panel.y0 + 21.0 * d), 11.0 * d, MUTED);
            let staff: Vec<(String, String, String, String, String)> = self.staff.iter().take(7).map(|s| {
                let app = self.world.space("origin").ok().and_then(|n| n.get(&format!("{}_name", s.space))).and_then(|t| t["text"].as_str()).map_or_else(|| s.space.replace('_', " "), str::to_string);
                let often = match (s.every, &s.when) {
                    (Some(e), _) if e >= 86400.0 => "daily".to_string(),
                    (Some(e), _) if e >= 3600.0 => format!("every {} h", (e / 3600.0).round()),
                    (Some(e), _) => format!("every {} min", (e / 60.0).round()),
                    (None, Some(st)) => format!("when {} change", st.replace('_', " ")),
                    _ => String::new(),
                };
                let doing = match s.status.as_str() {
                    "running" => "working now".to_string(),
                    "waiting" => "waiting for you to allow it".to_string(),
                    "failed" => "its last run failed".to_string(),
                    _ if !s.output.trim().is_empty() => s.output.split_whitespace().collect::<Vec<_>>().join(" "),
                    _ => match s.next_in { Some(n) if n >= 3600.0 => format!("next run in {} h", (n / 3600.0).round()), Some(n) => format!("next run in {} min", (n / 60.0).ceil()), None => "has not run yet".to_string() },
                };
                (s.space.clone(), s.label.clone(), format!("{app} · {often}"), doing, s.status.clone())
            }).collect();
            for (i, (space, label, about, doing, status)) in staff.into_iter().enumerate() {
                let r = Rect::new(panel.x0 + 10.0 * d, panel.y0 + 50.0 * d + i as f64 * rh, panel.x1 - 10.0 * d, panel.y0 + 50.0 * d + (i + 1) as f64 * rh - 4.0 * d);
                out.push(shape(RoundedRect::from_rect(r, 8.0 * d).to_path(0.1), Some(Paint::Solid(alpha(INK, if r.contains(self.mouse) { 0.08 } else { 0.0 }))), None));
                let dot = match status.as_str() { "running" => YOU, "waiting" => theme_in(&self.world, &self.space, "warn", "#f2c14e"), "failed" => theme_in(&self.world, &self.space, "coral", "#ff8a7a"), _ => alpha(INK, 0.35) };
                out.push(shape(Circle::new((r.x0 + 16.0 * d, r.y0 + 17.0 * d), 4.0 * d).to_path(0.1), Some(Paint::Solid(dot)), None));
                self.text(&mut out, &self.fitted(&label, 13.0 * d, r.width() * 0.5), Point::new(r.x0 + 30.0 * d, r.y0 + 8.0 * d), 13.0 * d, INK);
                let aw = self.fonts.width(&about, 11.0 * d).min(r.width() * 0.45);
                self.text(&mut out, &self.fitted(&about, 11.0 * d, r.width() * 0.45), Point::new(r.x1 - aw - 12.0 * d, r.y0 + 10.0 * d), 11.0 * d, MUTED);
                self.text(&mut out, &self.fitted(&doing, 11.0 * d, r.width() - 44.0 * d), Point::new(r.x0 + 30.0 * d, r.y0 + 29.0 * d), 11.0 * d, alpha(INK, 0.55));
                self.presses.push((r, Press::Go(space)));
            }
            if !held.is_empty() {
                self.text(&mut out, &self.fitted(&format!("Shared records: {held}"), 11.0 * d, pw - 40.0 * d), Point::new(panel.x0 + 20.0 * d, panel.y1 - 64.0 * d), 11.0 * d, MUTED);
            }
            // the person's switch: whether the staff's clock outlives the window
            let keep = db_path().with_extension("keep").exists();
            let row = Rect::new(panel.x0 + 10.0 * d, panel.y1 - 44.0 * d, panel.x1 - 10.0 * d, panel.y1 - 10.0 * d);
            self.text(&mut out, &self.fitted("Keep working when this window is closed", 12.0 * d, row.width() - 70.0 * d), Point::new(row.x0 + 10.0 * d, row.y0 + 9.0 * d), 12.0 * d, alpha(INK, 0.8));
            let sw = Rect::new(row.x1 - 44.0 * d, row.y0 + 7.0 * d, row.x1 - 10.0 * d, row.y0 + 27.0 * d);
            out.push(shape(RoundedRect::from_rect(sw, 10.0 * d).to_path(0.1), Some(Paint::Solid(if keep { YOU } else { alpha(INK, 0.18) })), None));
            let knob = if keep { sw.x1 - 10.0 * d } else { sw.x0 + 10.0 * d };
            out.push(shape(Circle::new((knob, sw.center().y), 7.5 * d).to_path(0.1), Some(Paint::Solid([255, 255, 255, 255])), None));
            self.presses.push((row, Press::KeepWorking));
        }
        // a publish that has finished says where the app now lives
        if let Some((space, child, _)) = &mut self.share_job {
            if let Ok(Some(_)) = child.try_wait() {
                use std::io::Read;
                let (mut o, mut e) = (String::new(), String::new());
                if let Some(mut p) = child.stdout.take() { let _ = p.read_to_string(&mut o); }
                if let Some(mut p) = child.stderr.take() { let _ = p.read_to_string(&mut e); }
                let reply: J = serde_json::from_str(o.trim()).or_else(|_| serde_json::from_str(e.trim())).unwrap_or(J::Null);
                self.share_said = Some(match reply["url"].as_str() {
                    Some(url) => {
                        clip_set(url);
                        if reply["updated"] == false { "Already up to date. Link copied.".to_string() } else { format!("{} Link copied.", if reply.get("updated").is_some() { "Updated." } else { "Published, private to you." }) }
                    }
                    None => format!("{}{}", reply["message"].as_str().or(reply["error"]["message"].as_str()).unwrap_or("Could not publish."), reply["hint"].as_str().or(reply["error"]["hint"].as_str()).map(|h| format!(" · {h}")).unwrap_or_default()),
                });
                let _ = space;
                self.share_job = None;
            }
            self.soon(100);
        }
        if let Some(space) = self.sharing.clone().filter(|s| self.world.spaces.contains_key(s.as_str())) {
            let title = self.world.space("origin").ok().and_then(|n| n.get(&format!("{space}_name"))).and_then(|t| t["text"].as_str()).map_or_else(|| space.replace('_', " "), str::to_string);
            let url = published_url(&space);
            let working = self.share_job.as_ref().map(|j| j.2.elapsed().as_secs());
            let mut rows: Vec<(&str, String, String, Press)> = vec![match &url {
                Some(u) => ("github", "Update on GitHub".to_string(), u.trim_start_matches("https://").to_string(), Press::ShareDo("github")),
                None => ("github", "Publish to GitHub".to_string(), "A private repository of its own: the app, a picture, a readme".to_string(), Press::ShareDo("github")),
            }];
            if url.is_some() {
                rows.push(("link", "Copy the link".to_string(), "Copies it and opens the repository".to_string(), Press::ShareDo("link")));
            }
            rows.push(("download", "Save as a file".to_string(), "One file anyone can drop on their window".to_string(), Press::ShareDo("file")));
            rows.push(("image", "Copy a picture".to_string(), "A PNG on the clipboard and in Downloads".to_string(), Press::ShareDo("picture")));
            self.presses.push((Rect::new(0.0, 0.0, w, h), Press::ShareClose));
            let rh = 54.0 * d;
            let (cw, ch) = (400.0 * d, 66.0 * d + rows.len() as f64 * rh + 44.0 * d);
            let card = Rect::new((w - cw) / 2.0, (h - ch) / 2.0, (w + cw) / 2.0, (h + ch) / 2.0);
            self.dialog(&mut out, card, SURFACE, d);
            self.presses.push((card, Press::Nothing));
            out.push(shape(Affine::translate((card.x0 + 24.0 * d, card.y0 + 22.0 * d)) * self.fonts.layout_with(&format!("Share {}", title.chars().take(28).collect::<String>()), 16.0 * d, Face { weight: 600.0, ..Face::SANS }), Some(Paint::Solid(INK)), None));
            let close = Rect::new(card.x1 - 46.0 * d, card.y0 + 16.0 * d, card.x1 - 16.0 * d, card.y0 + 46.0 * d);
            if close.contains(self.mouse) {
                out.push(shape(RoundedRect::from_rect(close, 7.0 * d).to_path(0.1), Some(Paint::Solid(alpha(INK, 0.08))), None));
            }
            self.icon(&mut out, "x", close.center(), 14.0 * d, MUTED);
            self.presses.push((close, Press::ShareClose));
            for (i, (icon, name, about, press)) in rows.into_iter().enumerate() {
                let r = Rect::new(card.x0 + 12.0 * d, card.y0 + 58.0 * d + i as f64 * rh, card.x1 - 12.0 * d, card.y0 + 58.0 * d + (i + 1) as f64 * rh - 4.0 * d);
                let busy_row = i == 0 && working.is_some();
                out.push(shape(RoundedRect::from_rect(r, 8.0 * d).to_path(0.1), Some(Paint::Solid(alpha(INK, if r.contains(self.mouse) && !busy_row { 0.1 } else { 0.0 }))), None));
                let at = Point::new(r.x0 + 26.0 * d, r.center().y);
                if icon == "github" {
                    static MARK: std::sync::OnceLock<BezPath> = std::sync::OnceLock::new();
                    let mark = MARK.get_or_init(|| BezPath::from_svg(GITHUB_MARK).unwrap_or_default());
                    out.push(shape(Affine::translate((at.x - 10.0 * d, at.y - 10.0 * d)) * Affine::scale(20.0 * d / 24.0) * mark.clone(), Some(Paint::Solid(INK)), None));
                } else {
                    self.icon(&mut out, icon, at, 17.0 * d, INK);
                }
                let name = match (busy_row, working) { (true, Some(t)) => format!("Publishing… {t}s"), _ => name };
                self.text(&mut out, &name, Point::new(r.x0 + 50.0 * d, r.y0 + 8.0 * d), 13.0 * d, INK);
                let about = self.fitted(&about, 11.0 * d, r.width() - 64.0 * d);
                self.text(&mut out, &about, Point::new(r.x0 + 50.0 * d, r.y0 + 27.0 * d), 11.0 * d, alpha(INK, 0.5));
                self.presses.push((r, if busy_row { Press::Nothing } else { press }));
            }
            let said = self.share_said.clone().unwrap_or_else(|| "The app's data goes with it. Secrets and connectors do not.".into());
            let said = self.fitted(&said, 11.5 * d, card.width() - 48.0 * d);
            self.text(&mut out, &said, Point::new(card.x0 + 24.0 * d, card.y1 - 34.0 * d), 11.5 * d, if self.share_said.is_some() { YOU } else { MUTED });
        }
        if let Some(space) = self.deleting.clone() {
            let title = self.world.space("origin").ok().and_then(|n| n.get(&format!("{space}_name"))).and_then(|t| t["text"].as_str()).map_or_else(|| space.replace('_', " "), str::to_string);
            self.presses.push((Rect::new(0.0, 0.0, w, h), Press::DeleteNo));
            let (cw, ch) = (360.0 * d, 150.0 * d);
            let card = Rect::new((w - cw) / 2.0, (h - ch) / 2.0, (w + cw) / 2.0, (h + ch) / 2.0);
            self.dialog(&mut out, card, SURFACE, d);
            self.presses.push((card, Press::Nothing));
            out.push(shape(Affine::translate((card.x0 + 24.0 * d, card.y0 + 24.0 * d)) * self.fonts.layout_with(&format!("Delete {}?", title.chars().take(26).collect::<String>()), 16.0 * d, Face { weight: 600.0, ..Face::SANS }), Some(Paint::Solid(INK)), None));
            self.text(&mut out, "The app and what is in it are removed. Undo brings it back.", Point::new(card.x0 + 24.0 * d, card.y0 + 54.0 * d), 12.0 * d, MUTED);
            let no = Rect::new(card.x1 - 196.0 * d, card.y1 - 54.0 * d, card.x1 - 110.0 * d, card.y1 - 22.0 * d);
            let yes = Rect::new(card.x1 - 102.0 * d, card.y1 - 54.0 * d, card.x1 - 22.0 * d, card.y1 - 22.0 * d);
            out.push(shape(RoundedRect::from_rect(no, 7.0 * d).to_path(0.1), Some(Paint::Solid(alpha(INK, if no.contains(self.mouse) { 0.12 } else { 0.07 }))), None));
            self.text(&mut out, "Cancel", Point::new(no.x0 + 21.0 * d, no.y0 + 8.0 * d), 12.5 * d, INK);
            let coral = theme_in(&self.world, &self.space, "coral", "#ff8a7a");
            out.push(shape(RoundedRect::from_rect(yes, 7.0 * d).to_path(0.1), Some(Paint::Solid(alpha(coral, if yes.contains(self.mouse) { 1.0 } else { 0.88 }))), None));
            self.text(&mut out, "Delete", Point::new(yes.x0 + 19.0 * d, yes.y0 + 8.0 * d), 12.5 * d, DARK);
            self.presses.push((no, Press::DeleteNo));
            self.presses.push((yes, Press::DeleteYes(space)));
        }
        // first run: who builds. One small card, one click; missing agents show the line that installs them.
        let setup_now = self.step_setup();
        if self.onboard {
            use medium_store::extra::SetupStep;
            let agents = medium_store::extra::known_agents();
            // a click outside closes it: the choice can wait, and a step that is running goes on
            self.presses.push((Rect::new(0.0, 0.0, w, h), Press::CloseSetup));
            let cw = 440.0 * d;
            let ch = 118.0 * d + agents.len() as f64 * 62.0 * d + 62.0 * d;
            let card = Rect::new((w - cw) / 2.0, (h - ch) / 2.0, (w + cw) / 2.0, (h + ch) / 2.0);
            self.dialog(&mut out, card, SURFACE, d);
            self.presses.push((card, Press::Nothing));
            out.push(shape(Affine::translate((card.x0 + 28.0 * d, card.y0 + 26.0 * d)) * self.fonts.layout_with("Choose an AI agent", 17.0 * d, Face { weight: 600.0, ..Face::SANS }), Some(Paint::Solid(INK)), None));
            let close = Rect::new(card.x1 - 46.0 * d, card.y0 + 16.0 * d, card.x1 - 16.0 * d, card.y0 + 46.0 * d);
            if close.contains(self.mouse) {
                out.push(shape(RoundedRect::from_rect(close, 7.0 * d).to_path(0.1), Some(Paint::Solid(alpha(INK, 0.08))), None));
            }
            self.icon(&mut out, "x", close.center(), 14.0 * d, MUTED);
            self.presses.push((close, Press::CloseSetup));
            let sub = self.fonts.wrap("Building with AI needs Codex or Claude. Kitsune can install one and open its sign-in page for you.", 13.0 * d, Face::SANS, cw - 56.0 * d);
            out.push(shape(Affine::translate((card.x0 + 28.0 * d, card.y0 + 62.0 * d)) * self.fonts.layout(&sub, 13.0 * d), Some(Paint::Solid(MUTED)), None));
            let mut y = card.y0 + 114.0 * d;
            let mut waiting_on: Option<String> = None;
            for (name, installed, _) in &agents {
                let r = Rect::new(card.x0 + 18.0 * d, y, card.x1 - 18.0 * d, y + 54.0 * d);
                let over = r.contains(self.mouse);
                let running = setup_now.as_ref().filter(|s| s.0 == *name);
                let checking = self.setup_check.as_deref() == Some(*name);
                let ready = if *installed { medium_store::extra::readiness(name) } else { None };
                if *installed && ready.is_none() {
                    self.soon(300);
                }
                // what the row says, and the one thing to press in it
                let (about, button): (String, Option<(&str, bool, Press)>) = match running {
                    Some((_, SetupStep::Install, line, _)) => (if line.is_empty() { "Installing…".to_string() } else { format!("Installing… {line}") }, Some(("Stop", false, Press::SetupStop))),
                    Some((_, SetupStep::SignIn, _, url)) => {
                        waiting_on = url.clone();
                        ("Finish signing in in your browser".to_string(), Some(match url { Some(u) => ("Open page", true, Press::OpenPage(u.clone())), None => ("Stop", false, Press::SetupStop) }))
                    }
                    None if checking => ("Checking…".to_string(), None),
                    None if !*installed => ("Not on this Mac yet".to_string(), Some(("Install", true, Press::Install(name.to_string())))),
                    None => match ready {
                        Some(true) => ("Ready".to_string(), Some(("Use", true, Press::Choose(name.to_string())))),
                        Some(false) => ("Installed · not signed in".to_string(), Some(("Sign in", true, Press::SignIn(name.to_string())))),
                        None => ("Installed · checking sign-in…".to_string(), Some(("Use", true, Press::Choose(name.to_string())))),
                    },
                };
                let live = *installed || running.is_some();
                out.push(shape(RoundedRect::from_rect(r, 8.0 * d).to_path(0.1), Some(Paint::Solid(alpha(INK, if over { 0.05 } else { 0.0 }))), Some((Paint::Solid(alpha(INK, 0.12)), 1.0 * d))));
                agent_mark(&mut out, name, Point::new(r.x0 + 28.0 * d, r.center().y), 22.0 * d, if live { INK } else { MUTED });
                out.push(shape(Affine::translate((r.x0 + 52.0 * d, r.y0 + 10.0 * d)) * self.fonts.layout_with(&nice(name), 14.5 * d, Face { weight: 560.0, ..Face::SANS }), Some(Paint::Solid(if live { INK } else { MUTED })), None));
                let mut room = r.x1 - r.x0 - 64.0 * d;
                if let Some((label, primary, press)) = button {
                    let lw = self.fonts.width(label, 12.5 * d);
                    let b = Rect::new(r.x1 - lw - 40.0 * d, r.y0 + 12.0 * d, r.x1 - 12.0 * d, r.y1 - 12.0 * d);
                    let on = b.contains(self.mouse);
                    if primary {
                        out.push(shape(RoundedRect::from_rect(b, 7.0 * d).to_path(0.1), Some(Paint::Solid(alpha(INK, if on { 1.0 } else { 0.92 }))), None));
                    } else {
                        out.push(shape(RoundedRect::from_rect(b, 7.0 * d).to_path(0.1), Some(Paint::Solid(alpha(INK, if on { 0.1 } else { 0.0 }))), Some((Paint::Solid(alpha(INK, 0.22)), 1.0 * d))));
                    }
                    self.text(&mut out, label, Point::new(b.x0 + 14.0 * d, b.y0 + 7.0 * d), 12.5 * d, if primary { DARK } else { INK });
                    // "Use" answers a press anywhere on its row, as before; the other steps want their button
                    self.presses.push((if matches!(press, Press::Choose(_)) { r } else { b }, press));
                    room -= lw + 44.0 * d;
                }
                let about = self.fitted(&about, 11.5 * d, room);
                self.text(&mut out, &about, Point::new(r.x0 + 52.0 * d, r.y0 + 30.0 * d), 11.5 * d, MUTED);
                y += 62.0 * d;
            }
            // under the rows: what went wrong, or what to do while the browser has the sign-in, or what this does
            let foot = Point::new(card.x0 + 28.0 * d, y + 8.0 * d);
            if let Some(url) = waiting_on {
                let mut x = foot.x + self.text(&mut out, "Browser did not open?", foot, 11.5 * d, MUTED) + 8.0 * d;
                for (label, press) in [("Copy the link", Press::CopyLink(url)), ("Stop", Press::SetupStop)] {
                    let lw = self.fonts.width(label, 11.5 * d);
                    let hit = Rect::new(x - 4.0 * d, foot.y - 4.0 * d, x + lw + 4.0 * d, foot.y + 18.0 * d);
                    self.text(&mut out, label, Point::new(x, foot.y), 11.5 * d, INK);
                    out.push(shape(Rect::new(x, foot.y + 15.0 * d, x + lw, foot.y + 16.0 * d).to_path(0.1), Some(Paint::Solid(alpha(INK, if hit.contains(self.mouse) { 0.9 } else { 0.35 }))), None));
                    self.presses.push((hit, press));
                    x += lw + 16.0 * d;
                }
            } else {
                let (said, tone) = match &self.setup_said {
                    Some(why) => (why.clone(), WARN),
                    None => ("Kitsune runs each maker’s own installer and sign-in. Your password never passes through Kitsune.".to_string(), MUTED),
                };
                let lines = self.fonts.wrap(&said, 11.5 * d, Face::SANS, cw - 56.0 * d);
                let lines: Vec<&str> = lines.lines().take(3).collect();
                out.push(shape(Affine::translate((foot.x, foot.y)) * self.fonts.layout(&lines.join("\n"), 11.5 * d), Some(Paint::Solid(tone)), None));
            }
        }
        if let Some((m, t)) = &self.message {
            let age = t.elapsed().as_secs_f64();
            if age < 4.0 {
                let size = 13.0 * d;
                let mw = self.fonts.width(m, size);
                // just above the dock, where the eye already is
                let top = floor - 32.0 * d;
                let r = Rect::new((w - mw) / 2.0 - 14.0 * d, top, (w + mw) / 2.0 + 14.0 * d, top + 30.0 * d);
                out.push(shape(RoundedRect::from_rect(r, 9.0 * d).to_path(0.1), Some(Paint::Solid(SURFACE)), Some((Paint::Solid(LINE), 1.0 * d))));
                self.text(&mut out, m, Point::new(r.x0 + 14.0 * d, r.y0 + 7.0 * d), size, INK);
            }
        }
        out.extend(menu_out);
        self.presses.extend(menu_presses);
        if std::env::var_os("MEDIUM_VIEW_RECORD").is_some() {
            // a film has no system pointer in it: draw one, gliding to where the script points
            let k = 1.0 - (-dt.max(0.0) * 9.0).exp();
            if self.pointer.x < 0.0 {
                self.pointer = self.mouse;
            }
            self.pointer = self.pointer + (self.mouse - self.pointer) * k;
            let at = self.pointer;
            if let Some(age) = self.clicked.map(|t| t.elapsed().as_secs_f64()).filter(|a| *a < 0.45) {
                let t = age / 0.45;
                out.push(shape(Circle::new(at, (8.0 + 16.0 * t) * d).to_path(0.1), None, Some((Paint::Solid(alpha(INK, 0.45 * (1.0 - t))), 1.6 * d))));
            }
            let mut arrow = BezPath::new();
            for (i, (px, py)) in [(0.0, 0.0), (0.0, 17.0), (4.6, 13.2), (7.6, 19.6), (10.2, 18.4), (7.2, 12.2), (12.6, 12.2)].into_iter().enumerate() {
                let q = Point::new(at.x + px * d, at.y + py * d);
                if i == 0 { arrow.move_to(q) } else { arrow.line_to(q) }
            }
            arrow.close_path();
            out.push(shape(arrow, Some(Paint::Solid([18, 22, 26, 255])), Some((Paint::Solid([255, 255, 255, 255]), 1.3 * d))));
        }
        self.side = side;
        match menu_drawn {
            Some((panel, rows)) => {
                self.menu_panel = Some(panel);
                self.menu_rows = rows;
            }
            None => {
                self.menu = None;
                self.menu_panel = None;
                self.menu_rows.clear();
            }
        }
        self.company_overlay(&mut out);
        self.book_overlay(&mut out);
        if self.files.preview{
            let mut hits=vec![];
            self.file_panel(&mut out,&mut hits,Rect::ZERO,d,true);
            if !hits.is_empty(){self.presses=hits;}
        }
        if self.file_over{
            let r=Rect::new(12.*d,12.*d,w-12.*d,h-12.*d);
            out.push(shape(RoundedRect::from_rect(r,16.*d).to_path(0.1),Some(Paint::Solid(alpha(YOU,0.06))),Some((Paint::Solid(YOU),2.*d))));
            let label="Drop to attach and preview";
            let rw=self.fonts.width(label,15.*d)+40.*d;
            out.push(shape(RoundedRect::from_rect(Rect::new((w-rw)/2.,h/2.-23.*d,(w+rw)/2.,h/2.+23.*d),12.*d).to_path(0.1),Some(Paint::Solid(INK)),None));
            self.text(&mut out,label,Point::new((w-rw)/2.+20.*d,h/2.-10.*d),15.*d,DARK);
        }
        if self.light {soften(&mut out,d);}
        // the opening screen: slow dashed orbits about the kitsune, which then settles into its place
        if let Some(began) = self.splash {
            let t = began.elapsed().as_secs_f64();
            let (hold, leave) = if reduced { (0.8, 0.25) } else { (SPLASH_HOLD, SPLASH_LEAVE) };
            if t >= hold + leave {
                self.splash = None;
                if let Some((c, size)) = fox_spot {
                    self.fox.draw(&mut out, c, size, INK);
                }
            } else {
                let ease = |x: f64| { let x = x.clamp(0.0, 1.0); x * x * (3.0 - 2.0 * x) };
                let (come, go) = (ease(t / 0.8), ease((t - hold) / leave));
                out.push(shape(Rect::new(0.0, 0.0, w, h).to_path(0.1), Some(Paint::Solid([bg[0], bg[1], bg[2], (255.0 * (1.0 - go)) as u8])), None));
                let centre = Point::new(w / 2.0, h / 2.0);
                kitsune::orbits(&mut out, centre, w.max(h) * 0.37, if reduced { 0.0 } else { t + 40.0 }, INK, come * (1.0 - go), d);
                let big = (w.min(h) * 0.3).clamp(110.0 * d, 280.0 * d);
                let (to, small) = fox_spot.unwrap_or((centre, big));
                let at = Point::new(centre.x + (to.x - centre.x) * go, centre.y + (to.y - centre.y) * go);
                self.fox.draw(&mut out, at, big + (small - big) * go, alpha(INK, come));
                if go <= 0.0 {
                    self.presses = vec![(Rect::new(0.0, 0.0, w, h), Press::Nothing)];
                }
                busy = true;
            }
        }
        (out, busy)
    }

    fn frame(&mut self) -> bool {
        let mut clock = Clock::start();
        let elapsed=self.last_frame.elapsed().as_secs_f64();
        let dt=elapsed.min(0.1);
        self.last_frame = Instant::now();
        self.again.set(None);
        let mut busy = false;
        // gliding scrolls: each frame covers a part of the way left, more of it the longer the frame took
        // the opening screen starts when the window first draws, not while it was still being made
        if self.frames < 2 && self.splash.is_some() {
            self.splash = Some(Instant::now());
        }
        let mut rebuild=std::mem::take(&mut self.hover_dirty);
        // the dock opening or folding, and anything else that changes the room the space has
        if self.step_dock(dt) {
            busy = true;
        }
        let kept = self.ribbon() + self.crown();
        if (kept - self.laid).abs() > 0.5 {
            self.laid = kept;
            rebuild = true;
        }
        // the kitsune thinks while agents work, sways while the person is about, and rests when they are away
        let mood = if self.reduced_motion() { kitsune::Mood::Still } else if self.splash.is_some() || !self.jobs.is_empty() { kitsune::Mood::Thinking } else if self.focused && self.stirred.elapsed() < Duration::from_secs(20) { kitsune::Mood::Idle } else { kitsune::Mood::Still };
        self.fox_moving = self.fox.step(elapsed, mood);
        if !self.glide.is_empty() {
            let part = 1.0 - (-dt * 18.0).exp();
            let mut arrived = vec![];
            for (key, goal) in &self.glide {
                let shown = self.scrolls.get(key).copied().unwrap_or(*goal);
                let left = goal - shown;
                let next = if left.abs() < 0.35 { arrived.push(key.clone()); *goal } else { shown + left * part };
                self.scrolls.insert(key.clone(), next);
            }
            for key in arrived {
                self.glide.remove(&key);
            }
            rebuild=true;
            busy = true;
        }
        if let Some(t) = &self.tween {
            let k = (t.start.elapsed().as_secs_f64() / 0.42).min(1.0);
            let e = 1.0 - (1.0 - k).powi(3);
            // interpolate scale geometrically so the zoom feels even
            let s = t.from.scale * (t.to.scale / t.from.scale).powf(e);
            let f = if (t.to.scale - t.from.scale).abs() < 1e-9 { e } else { (s - t.from.scale) / (t.to.scale - t.from.scale) };
            self.cam = Camera { scale: s, x: t.from.x + (t.to.x - t.from.x) * f, y: t.from.y + (t.to.y - t.from.y) * f };
            busy = true;
            if k >= 1.0 {
                let enter = self.tween.take().and_then(|t| t.enter);
                if let Some(space) = enter {
                    self.arrive(space);
                }
            }
        }
        // simulated time: entities with a tick behaviour are stepped here, about thirty times a second, in this
        // window's copy of the world only. Nothing is committed; leaving the space or any real change resets it.
        let tickers: Vec<String> = self.world.space(&self.space).map(|n| n.iter().filter(|(_, v)| v.get("tick").is_some()).map(|(k, _)| k.clone()).collect()).unwrap_or_default();
        if !tickers.is_empty() && self.down.is_none() {
            let dt = self.last_step.elapsed().as_secs_f64();
            if dt >= 0.03 {
                self.last_step = Instant::now();
                let ops: Vec<J> = tickers.iter().map(|id| json!({"op": "activate", "space": self.space, "id": id, "tick": dt.min(0.1)})).collect();
                if let Ok((next, _)) = apply_batch(&self.world, &ops) {
                    self.world = next;
                    rebuild=true;
                }
            }
            busy = true;
        }
        let gliding = !self.tweens.is_empty();
        if self.settle() < 1.0 || self.settling || gliding {
            // one last rebuild after settling, so the figure comes to rest exactly
            self.settling = self.settle() < 1.0;
            rebuild=true;
            busy = true;
        } else if self.proj.as_ref().is_some_and(|p| p.uses_time) {
            // a space that follows the clock moves sixty times a second
            rebuild = true;
            self.soon(15);
        }
        clock.lap(0);
        if rebuild{self.rebuild(false);}
        clock.lap(1);
        let now = Instant::now();
        self.fresh.retain(|_, (t, _)| now < *t + Duration::from_millis(600));
        busy |= !self.fresh.is_empty();
        let (over, moving) = self.overlays(elapsed);
        busy |= moving;
        clock.lap(2);
        let view = self.view();
        let (w, h) = self.size();
        let d = self.dpi();
        let bg = theme_in(&self.world, &self.space, "bg", "#06141b");
        let Some(gpu) = &mut self.gpu else { return false };
        gpu.scene.reset();
        // the field: a fine grid of dots that belongs to the world, so panning and zooming read as moving through a
        // place. Dots brighten smoothly near the pointer; a change sends a soft ring outward; grid levels cross-fade.
        let inv = view.inverse();
        let vis = inv.transform_rect_bbox(Rect::new(0.0, 0.0, w, h));
        let k = view.as_coeffs()[0];
        let ideal = 13.0 * d / k;
        let level = ideal.log2();
        let fine = 2f64.powf(level.floor());
        let fade = level - level.floor();
        self.ripples.retain(|(_, t)| t.elapsed().as_secs_f64() < 1.5);
        busy |= !self.ripples.is_empty();
        let pointer = inv * self.mouse;
        let reach = 150.0 * d / k;
        let ink = theme_in(&self.world, &self.space, "ink", "#ededed");
        let base = [0.05, 0.09, 0.14, 0.2, 0.28, 0.36];
        let waves:Vec<_>=self.ripples.iter().map(|(c,t)|(*c,t.elapsed().as_secs_f64())).collect();
        let half = 0.62 * d / k;
        let dot = |gx: f64, gy: f64| Rect::new(gx - half, gy - half, gx + half, gy + half);
        // the dots of one level of the grid inside an area
        let dots = |area: Rect, step: f64, each: &mut dyn FnMut(f64, f64)| {
            let mut gy = (area.y0 / step).floor() * step;
            while gy <= area.y1 {
                let mut gx = (area.x0 / step).floor() * step;
                while gx <= area.x1 {
                    // the coarse grid's points are drawn once, by the coarse pass
                    if !(step == fine && (gx / (fine * 2.0)).fract().abs() < 1e-6 && (gy / (fine * 2.0)).fract().abs() < 1e-6) {
                        each(gx, gy);
                    }
                    gx += step;
                }
                gy += step;
            }
        };
        let levels = [(fine * 2.0, 1.0), (fine, 1.0 - fade)];
        let quiet = |weight: f64| usize::from(weight >= 0.5);
        // at rest they are the same in every frame, so they are kept until the view, the window or the theme changes
        let key = (view.as_coeffs(), w, h, ink);
        if self.field.as_ref().is_none_or(|(k, _)| *k != key) {
            let mut still = Scene::new();
            for (step, weight) in levels {
                if weight > 0.02 {
                    let mut path = BezPath::new();
                    dots(vis, step, &mut |gx, gy| path.extend(dot(gx, gy).path_elements(0.1)));
                    still.fill(Fill::NonZero, view, rgba(alpha(ink, base[quiet(weight)])), None, &path);
                }
            }
            self.field = Some((key, still));
        }
        if let Some((_, still)) = &self.field {
            gpu.scene.append(still, None);
        }
        // and only the ones near the pointer or on a ring are drawn again, brighter
        let near = Rect::from_center_size(pointer, (reach * 2.0, reach * 2.0)).intersect(vis);
        let area = if waves.is_empty() { near } else { vis };
        if area.width() > 0.0 && area.height() > 0.0 {
            let mut lit: Vec<(f32, BezPath)> = vec![];
            for (step, weight) in levels {
                if weight <= 0.02 {
                    continue;
                }
                let from = base[quiet(weight)];
                let mut buckets: Vec<BezPath> = vec![BezPath::new(); 6];
                dots(area, step, &mut |gx, gy| {
                    let close = (1.0 - (gx - pointer.x).hypot(gy - pointer.y) / reach).clamp(0.0, 1.0);
                    let rung = waves.iter().map(|(c, age)| {
                        let off = ((gx - c.x).hypot(gy - c.y) * k / d - 30.0 - 340.0 * age).abs();
                        (1.0 - off / 22.0).clamp(0.0, 1.0) * (1.0 - age / 1.5)
                    }).fold(0.0, f64::max);
                    let lift = (close * close * 0.7 + rung * 0.8).min(1.0);
                    let b = ((lift * 4.99) as usize + quiet(weight)).min(5);
                    if b > quiet(weight) {
                        buckets[b].extend(dot(gx, gy).path_elements(0.1));
                    }
                });
                // what is already there shows through, so this adds only the difference
                lit.extend(buckets.into_iter().zip(base).filter(|(p, _)| !p.is_empty()).map(|(p, a)| (((a - from) / (1.0 - from)) as f32, p)));
            }
            for (a, path) in lit {
                gpu.scene.fill(Fill::NonZero, view, rgba(alpha(ink, a.into())), None, &path);
            }
        }
        clock.lap(3);
        let mut world = ScenePainter { scene: &mut gpu.scene, t: view, pics: &self.pics };
        let fresh = &self.fresh;
        paint_with(&self.cmds, vis, &mut world, &|source| fresh.get(source).map_or(1.0, |(t, _)| {
            if now < *t {
                return 0.0;
            }
            let k = (now.duration_since(*t).as_secs_f64() / 0.45).min(1.0);
            1.0 - (1.0 - k).powi(2)
        }));
        if !self.light {
            let vignette = vello::peniko::Gradient::new_radial((w / 2.0, h / 2.0), (w.hypot(h) / 2.0) as f32)
                .with_stops([rgba([0,0,0,0]),rgba([0,0,0,0]),rgba([0,0,0,120])]);
            gpu.scene.fill(Fill::NonZero, Affine::IDENTITY, &vignette, None, &Rect::new(0.0,0.0,w,h));
        }
        let none = Pics::new();
        let mut top = ScenePainter { scene: &mut gpu.scene, t: Affine::IDENTITY, pics: &none };
        paint(&over, Rect::new(0.0, 0.0, w, h), &mut top);

        clock.lap(4);
        let dev = &gpu.cx.devices[gpu.surface.dev_id];
        let params = RenderParams { base_color: rgba(bg), width: w as u32, height: h as u32, antialiasing_method: AaConfig::Area };
        if gpu.renderer.render_to_texture(&dev.device, &dev.queue, &gpu.scene, &gpu.surface.target_view, &params).is_err() {
            return busy;
        }
        if std::env::var_os("MEDIUM_VIEW_TIMING_GPU").is_some() {
            let _ = dev.device.poll(vello::wgpu::PollType::wait_indefinitely());
        }
        clock.lap(5);
        // self-check: write exactly what was drawn to a PNG, so the picture can be verified without watching the screen
        let wanted = self.shot.take().map(std::ffi::OsString::from).or_else(|| std::env::var_os("MEDIUM_VIEW_SHOT").filter(|_| self.frames + 1 == std::env::var("MEDIUM_VIEW_FRAMES").ok().and_then(|n| n.parse().ok()).unwrap_or(u64::MAX)));
        let filming = std::env::var_os("MEDIUM_VIEW_RECORD").filter(|_| self.frames >= 2);
        if let (Some(path), None) = (&filming, &self.film) {
            self.film = Film::start(path, w as u32, h as u32);
        }
        let film_due = self.film.as_ref().is_some_and(|f| f.due() > 0);
        if wanted.is_some() || film_due {
            use vello::wgpu;
            let (tw, th) = (w as u32, h as u32);
            let tex = dev.device.create_texture(&wgpu::TextureDescriptor {
                label: None, size: wgpu::Extent3d { width: tw, height: th, depth_or_array_layers: 1 }, mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm, usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::TEXTURE_BINDING, view_formats: &[],
            });
            let _ = gpu.renderer.render_to_texture(&dev.device, &dev.queue, &gpu.scene, &tex.create_view(&Default::default()), &params);
            let row = (tw * 4).div_ceil(256) * 256;
            let buf = dev.device.create_buffer(&wgpu::BufferDescriptor { label: None, size: (row * th) as u64, usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
            let mut enc = dev.device.create_command_encoder(&Default::default());
            enc.copy_texture_to_buffer(tex.as_image_copy(), wgpu::TexelCopyBufferInfo { buffer: &buf, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: None } }, wgpu::Extent3d { width: tw, height: th, depth_or_array_layers: 1 });
            dev.queue.submit([enc.finish()]);
            buf.map_async(wgpu::MapMode::Read, .., |_| {});
            let _ = dev.device.poll(wgpu::PollType::wait_indefinitely());
            if let Ok(data) = buf.get_mapped_range(..) {
                let mut pixels = Vec::with_capacity((tw * th * 4) as usize);
                for y in 0..th {
                    pixels.extend_from_slice(&data[(y * row) as usize..(y * row + tw * 4) as usize]);
                }
                if let Some(f) = self.film.as_mut().filter(|_| film_due) {
                    f.write(&pixels, tw, th);
                }
                if let Some(f) = wanted.and_then(|path| std::fs::File::create(&path).ok()) {
                    let mut e = png::Encoder::new(std::io::BufWriter::new(f), tw, th);
                    e.set_color(png::ColorType::Rgba);
                    e.set_depth(png::BitDepth::Eight);
                    let _ = e.write_header().and_then(|mut wr| wr.write_image_data(&pixels));
                }
            }
        }
        // counted here so a hidden window, which macOS will not present to, still completes a self-check
        self.frames += 1;
        use vello::wgpu::CurrentSurfaceTexture as T;
        let frame = match gpu.surface.surface.get_current_texture() {
            T::Success(t) | T::Suboptimal(t) => t,
            _ => {
                gpu.cx.configure_surface(&gpu.surface);
                clock.unseen();
                return true;
            }
        };
        let mut enc = dev.device.create_command_encoder(&Default::default());
        gpu.surface.blitter.copy(&dev.device, &mut enc, &gpu.surface.target_view, &frame.texture.create_view(&Default::default()));
        dev.queue.submit([enc.finish()]);
        dev.queue.present(frame);
        clock.lap(6);
        clock.done(elapsed, rebuild);
        Clock::felt(false);
        busy
    }
}

/// Whether a state's number may be shown on its way from one value to the next: it is displayed somewhere, as a figure or
/// a size, and nowhere is it which one (compared, or a place in a list). A selection that rolled from row 2 to row 5
/// would light up rows 3 and 4 on the way.
fn rolls(nodes: &serde_json::Map<String, J>, id: &str) -> bool {
    /// None: not read here. Some(true): read as an amount.
    fn read(j: &J, id: &str, which: bool) -> Option<bool> {
        let a = j.as_array()?;
        let op = a.first().and_then(J::as_str).unwrap_or("");
        if op == "@" {
            return (a.get(1).and_then(J::as_str) == Some(id)).then_some(!which);
        }
        let mut found = None;
        for (i, x) in a.iter().enumerate().skip(1) {
            let which = which || matches!(op, "eq" | "ne" | "get" | "slice" | "range" | "mod" | "put" | "remove" | "insert" | "find") || (op == "if" && i == 1);
            match read(x, id, which) {
                Some(false) => return Some(false),
                Some(true) => found = Some(true),
                None => {}
            }
        }
        found
    }
    let mut shown = false;
    for (k, v) in nodes.values().filter_map(J::as_object).flatten().filter(|(k, _)| !matches!(k.as_str(), "action" | "drag" | "tick" | "shape")) {
        match if k == "edit" && v.is_string() { None } else { read(v, id, k == "each") } {
            Some(false) => return false,
            Some(true) => shown = true,
            None => {}
        }
    }
    shown
}

/// What the company's clock does on its own thread and its own connection, so the window never waits for it.
enum Kept {
    Budget(J),
    Started(Vec<(String, String)>),
}

/// The clock: refreshes what the world reads from files and the company every two seconds, starts the staff whose time
/// has come every five, and measures the machine every second while somebody is looking.
struct Keeper {
    news: std::sync::mpsc::Receiver<Kept>,
    /// whether the machine's numbers are on show
    looking: Arc<std::sync::atomic::AtomicBool>,
    staffed: Arc<std::sync::atomic::AtomicBool>,
}

impl Keeper {
    fn start() -> Keeper {
        use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
        let (say, news) = std::sync::mpsc::channel();
        let (looking, staffed) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
        let (look, staff) = (looking.clone(), staffed.clone());
        std::thread::spawn(move || {
            let Ok(mut store) = Store::open(&db_path(), None) else { return };
            let long_ago = Instant::now() - Duration::from_secs(60);
            let (mut files, mut clock, mut machine) = (long_ago, Instant::now(), long_ago);
            // the window holds the other end of both flags; when it goes, so does this
            while Arc::strong_count(&look) > 1 {
                if look.load(Relaxed) && machine.elapsed() >= Duration::from_secs(1) {
                    machine = Instant::now();
                    if let Ok(b) = medium_store::scheduler::status() {
                        let _ = say.send(Kept::Budget(b));
                    }
                }
                if files.elapsed() >= Duration::from_secs(2) {
                    files = Instant::now();
                    let _ = store.refresh_ports();
                    if std::fs::metadata(format!("{}-wal", db_path().display())).is_ok_and(|m| m.len() > 4_000_000) {
                        store.fold();
                    }
                }
                if staff.load(Relaxed) && clock.elapsed() >= Duration::from_secs(5) {
                    clock = Instant::now();
                    if let Ok(started) = store.fire_triggers() {
                        if !started.is_empty() {
                            let _ = say.send(Kept::Started(started));
                        }
                    }
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        });
        Keeper { news, looking, staffed }
    }
}

/// Where a frame's time goes, written out when MEDIUM_VIEW_TIMING names a file: milliseconds between frames, then
/// for stepping, rebuilding the space, the window's own parts, the field, the painting, the renderer and showing it.
struct Clock(Option<(Instant, [f64; 7])>);
/// When the last scripted click began, until its frame is shown.
static CLICKED: std::sync::Mutex<Option<Instant>> = std::sync::Mutex::new(None);

impl Clock {
    fn start() -> Clock {
        static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        Clock(ON.get_or_init(|| std::env::var_os("MEDIUM_VIEW_TIMING").is_some()).then(|| (Instant::now(), [0.0; 7])))
    }
    fn lap(&mut self, part: usize) {
        if let Some((at, parts)) = &mut self.0 {
            parts[part] += at.elapsed().as_secs_f64() * 1000.0;
            *at = Instant::now();
        }
    }
    /// What a person feels: from a scripted click to the first frame after it being handed to the screen, as "! ms".
    fn felt(begins: bool) {
        use std::io::Write;
        let Some(path) = std::env::var_os("MEDIUM_VIEW_TIMING") else { return };
        let Ok(mut at) = CLICKED.lock() else { return };
        if begins {
            *at = Some(Instant::now());
        } else if let Some(t) = at.take() {
            let ms = t.elapsed().as_secs_f64() * 1000.0;
            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
                let _ = writeln!(f, "! {ms:.1}");
            }
        }
    }
    /// The part of that which was the click's own work, before any drawing, as "> ms".
    fn worked() {
        use std::io::Write;
        let (Some(path), Some(at)) = (std::env::var_os("MEDIUM_VIEW_TIMING"), CLICKED.lock().ok().and_then(|a| *a)) else { return };
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
            let _ = writeln!(f, "> {:.2}", at.elapsed().as_secs_f64() * 1000.0);
        }
    }
    /// A frame drawn while the system shows none (the screen is locked, the window covered): its parts, as "~".
    fn unseen(&self) {
        use std::io::Write;
        let (Some((_, parts)), Some(path)) = (&self.0, std::env::var_os("MEDIUM_VIEW_TIMING")) else { return };
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
            let _ = writeln!(f, "~ {}", parts.iter().map(|p| format!("{p:.2}")).collect::<Vec<_>>().join(" "));
        }
    }
    /// The work between two frames, when it was long enough to hold one up.
    fn between(&mut self, what: &str) {
        use std::io::Write;
        let (Some((at, _)), Some(path)) = (&mut self.0, std::env::var_os("MEDIUM_VIEW_TIMING")) else { return };
        let ms = at.elapsed().as_secs_f64() * 1000.0;
        *at = Instant::now();
        if ms > 2.0 {
            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
                let _ = writeln!(f, "@ {ms:.1} {what}");
            }
        }
    }
    fn done(&self, since: f64, rebuilt: bool) {
        use std::io::Write;
        let (Some((_, parts)), Some(path)) = (&self.0, std::env::var_os("MEDIUM_VIEW_TIMING")) else { return };
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
            let parts: Vec<String> = parts.iter().map(|p| format!("{p:.2}")).collect();
            let _ = writeln!(f, "{:.1} {} {}", since * 1000.0, u8::from(rebuilt), parts.join(" "));
        }
    }
}

/// A film of the window, for demonstrations: every frame as it was drawn goes to ffmpeg at a steady rate.
/// Started by MEDIUM_VIEW_RECORD=path.mp4 (ffmpeg must be on the PATH); it ends when the window closes.
struct Film {
    child: std::process::Child,
    pipe: Option<std::process::ChildStdin>,
    size: (u32, u32),
    started: Instant,
    written: u64,
}

impl Film {
    const RATE: f64 = 30.0;
    fn start(path: &std::ffi::OsStr, w: u32, h: u32) -> Option<Film> {
        let mut child = std::process::Command::new("ffmpeg")
            .args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &format!("{w}x{h}"), "-r", "30", "-i", "-", "-c:v", "h264_videotoolbox", "-b:v", "40M", "-pix_fmt", "yuv420p"])
            .arg(path).stdin(std::process::Stdio::piped()).spawn().ok()?;
        let pipe = child.stdin.take();
        Some(Film { child, pipe, size: (w, h), started: Instant::now(), written: 0 })
    }
    /// How many frames the film is behind the clock.
    fn due(&self) -> u64 {
        ((self.started.elapsed().as_secs_f64() * Film::RATE) as u64).saturating_sub(self.written).min(12)
    }
    fn write(&mut self, pixels: &[u8], w: u32, h: u32) {
        use std::io::Write;
        if (w, h) != self.size {
            return;
        }
        for _ in 0..self.due().max(1) {
            if let Some(p) = self.pipe.as_mut() {
                let _ = p.write_all(pixels);
            }
            self.written += 1;
        }
    }
}

impl Drop for Film {
    fn drop(&mut self) {
        self.pipe = None;
        let _ = self.child.wait();
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let window = Arc::new(el.create_window(Window::default_attributes().with_title(option_env!("KITSUNE_TITLE").unwrap_or("Kitsune")).with_min_inner_size(LogicalSize::new(520.,420.)).with_inner_size(LogicalSize::new(1280.0, 800.0))).expect("window"));
        let size = window.inner_size();
        let mut cx = RenderContext::new();
        let surface = pollster::block_on(cx.create_surface(window.clone(), size.width.max(1), size.height.max(1), vello::wgpu::PresentMode::AutoVsync)).expect("surface");
        let renderer = Renderer::new(&cx.devices[surface.dev_id].device, RendererOptions { antialiasing_support: vello::AaSupport::area_only(), ..Default::default() }).expect("renderer");
        self.gpu = Some(Gpu { cx, surface, renderer, scene: Scene::new() });
        self.window = Some(window);
        self.keeper = Some(Keeper::start());
        self.redraw();
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::Resized(s) => {
                if let Some(g) = &mut self.gpu {
                    g.cx.resize_surface(&mut g.surface, s.width.max(1), s.height.max(1));
                }
                if self.proj.as_ref().is_some_and(|p| p.uses_window) {
                    self.rebuild(false);
                }
                self.redraw();
            }
            WindowEvent::RedrawRequested => {
                if self.frame() || std::env::var_os("MEDIUM_VIEW_FRAMES").is_some() || (!self.play.is_empty() && !self.resting()) || self.film.is_some() {
                    self.redraw();
                }
                if !self.play.is_empty() && self.play_step() {
                    el.exit();
                }
                if std::env::var_os("MEDIUM_VIEW_FRAMES").is_some_and(|n| n.to_string_lossy().parse::<u64>().is_ok_and(|n| self.frames >= n)) {
                    el.exit();
                }
            }
            WindowEvent::Focused(false)=>{self.focused=false;self.prompt.drag=None;self.mods=ModifiersState::empty();}
            WindowEvent::Focused(true)=>{self.focused=true;self.stirred=Instant::now();self.redraw();}
            WindowEvent::ModifiersChanged(m) => self.mods = m.state(),
            // a file dropped on the window is attached to what the person asks next
            WindowEvent::HoveredFile(_) => {
                self.file_over = true;
                self.redraw();
            }
            WindowEvent::HoveredFileCancelled => {
                self.file_over = false;
                self.redraw();
            }
            WindowEvent::DroppedFile(path) => {
                self.dropped(path);
                self.redraw();
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.pointer_at(Point::new(position.x, position.y));
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let at = self.mouse;
                match (state, button) {
                    (ElementState::Pressed, MouseButton::Left) if !self.book.open && !self.files.preview && self.prompt.max_scroll()>0. && self.menu.is_none()
                        && self.prompt.track.inflate(6.*self.dpi(),0.).contains(at)
                        && self.presses.iter().rev().find(|(r,_)|r.contains(at)).is_some_and(|(_,p)|matches!(p,Press::Ask))=>{
                        let thumb=self.prompt.thumb();
                        self.prompt.drag=Some(if thumb.inflate(6.*self.dpi(),0.).contains(at){at.y-thumb.y0}else{thumb.height()/2.});
                        self.prompt.move_thumb(at.y);
                    }
                    (ElementState::Released, MouseButton::Left) if self.prompt.drag.is_some()=>{self.prompt.drag=None;}
                    (ElementState::Pressed, MouseButton::Left) => self.pressed_at(at),
                    (ElementState::Released, MouseButton::Left) => self.released_at(at),
                    (ElementState::Released, MouseButton::Right) => self.click(at, true),
                    _ => {}
                }
                self.redraw();
            }
            // a space that fills the window is an app, not a canvas: it scrolls inside itself and is never
            // slid or zoomed out of place (that showed as its lower part cut off after scrolling past its end)
            WindowEvent::MouseWheel { delta,.. } if self.book.open=>{
                let dy=match delta{MouseScrollDelta::PixelDelta(p)=>p.y,MouseScrollDelta::LineDelta(_,y)=>y as f64*40.};
                self.book.scroll(dy);
                self.redraw();
            }
            WindowEvent::MouseWheel { delta,.. } if self.files.preview=>{
                self.files.scroll+=match delta { MouseScrollDelta::PixelDelta(p)=>p.y/self.dpi(),MouseScrollDelta::LineDelta(_,y)=>y as f64*40. };
                if self.files.scroll.abs()>=90.{
                    self.turn_page(if self.files.scroll>0.{-1}else{1});
                    self.files.scroll=0.;
                    self.redraw();
                }
            }
            WindowEvent::MouseWheel { delta, .. } if self.fills_window() => {
                let dy = match delta { MouseScrollDelta::PixelDelta(p) => p.y, MouseScrollDelta::LineDelta(_, y) => y as f64 * 40.0 };
                self.scroll_at(self.mouse, dy, matches!(delta, MouseScrollDelta::LineDelta(..)));
                self.cam = HOME;
                self.tween = None;
                self.redraw();
            }
            WindowEvent::PinchGesture { .. } if self.fills_window() => {}
            WindowEvent::MouseWheel { delta, .. } => {
                match delta {
                    MouseScrollDelta::PixelDelta(p) if !self.mods.super_key() && !self.mods.control_key() && self.scroll_at(self.mouse, p.y, false) => {}
                    MouseScrollDelta::LineDelta(_, y) if !self.mods.super_key() && !self.mods.control_key() && self.scroll_at(self.mouse, y as f64 * 40.0, true) => {}
                    MouseScrollDelta::PixelDelta(p) if !self.mods.super_key() && !self.mods.control_key() => {
                        let k = self.fit().as_coeffs()[0];
                        self.cam.x += p.x / k;
                        self.cam.y += p.y / k;
                    }
                    MouseScrollDelta::PixelDelta(p) => self.zoom_about(self.mouse, (p.y / 240.0).exp()),
                    MouseScrollDelta::LineDelta(_, y) => self.zoom_about(self.mouse, (y as f64 / 6.0).exp()),
                }
                self.tween = None;
                self.redraw();
            }
            WindowEvent::PinchGesture { delta, .. } => {
                self.zoom_about(self.mouse, (delta * 1.6).exp());
                self.tween = None;
                self.redraw();
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                let text = event.text.as_ref().map(|t| t.to_string());
                let key=if self.mods.super_key() || self.mods.control_key(){
                    clipboard_key(&event.logical_key,event.physical_key)
                }else{event.logical_key};
                self.key_pressed(&key, text.as_deref());
            }
            _ => {}
        }
    }

    /// Closing the window ends the requests it started, with every agent working on them: nothing is left
    /// spending quota where the person cannot see it. Staff are another matter (see `keep_working`).
    fn exiting(&mut self, _: &ActiveEventLoop) {
        for mut j in std::mem::take(&mut self.jobs) {
            let _ = std::process::Command::new("kill").args(["-TERM", &format!("-{}", j.child.id())]).status();
            let _ = j.child.wait();
            if let Some(k) = self.store.asks(10).ok().and_then(|a| a.into_iter().find(|k| k.status == "working")) {
                let _ = self.store.set_ask(k.id, "stopped", &j.agent);
            }
            self.store.record(&j.agent, "refused", &j.space, "stopped: the window was closed");
        }
        if db_path().with_extension("keep").exists() && !self.staff.is_empty() {
            use std::os::unix::process::CommandExt;
            let mut cmd = std::process::Command::new(medium_store::extra::home().join("medium"));
            cmd.arg("keep").process_group(0).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
            let _ = cmd.spawn();
        }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        let mut clock = Clock::start();
        if let Some(keeper) = &self.keeper {
            use std::sync::atomic::Ordering::Relaxed;
            keeper.looking.store(self.drawer || !self.jobs.is_empty(), Relaxed);
            keeper.staffed.store(!self.staff.is_empty(), Relaxed);
            for news in keeper.news.try_iter().collect::<Vec<_>>() {
                match news {
                    Kept::Budget(b) => self.budget = b,
                    Kept::Started(started) => {
                        start_runner();
                        if let Some((space, id)) = started.first() {
                            let who = self.staff.iter().find(|s| s.space == *space && s.id == *id).map_or(id.clone(), |s| s.label.clone());
                            self.say(if started.len() == 1 { format!("{who} started work.") } else { format!("{who} and {} more started work.", started.len() - 1) });
                        }
                        self.refresh_side_tables();
                    }
                }
                self.redraw();
            }
        }
        if self.message.as_ref().is_some_and(|(_,t)|t.elapsed()>=Duration::from_secs(4)){self.message=None;self.redraw();}
        if !self.cursors.is_empty() && (0.95..1.2).contains(&self.mouse_moved.elapsed().as_secs_f64()){self.redraw();}
        if self.asking.is_some() && self.desk.is_none() && !self.onboard
            && self.last_frame.elapsed()>=Duration::from_millis(450) {self.redraw();}
        clock.between("machine");
        self.poll_watch();
        if self.book.poll(){self.redraw();}
        if self.files.poll(&self.attached,self.window.as_ref()){self.redraw();}
        if self.desk.as_mut().is_some_and(company::Desk::poll_intake) {self.redraw();}
        clock.between("books");
        // this person is here: written by this connection, which is the one that knows who they are
        if self.last_here.elapsed() >= Duration::from_secs(20) {
            self.last_here = Instant::now();
            self.store.here_now("");
        }
        clock.between("staff");
        if self.last_poll.elapsed() >= Duration::from_millis(120) && self.poll() {
            self.redraw();
        }
        clock.between("poll");
        self.collect_results();
        clock.between("results");
        // connectors: every so often the engine runs the ones that are due, in its own process so a slow
        // service never holds up the window
        if self.last_sync.elapsed() >= Duration::from_secs(15) {
            self.last_sync = Instant::now();
            let running = self.syncing.as_mut().is_some_and(|c| matches!(c.try_wait(), Ok(None)));
            let root = db_path().parent().unwrap_or(std::path::Path::new(".")).to_path_buf();
            if !running && !medium_store::extra::connectors_due(&root).is_empty() {
                self.syncing = std::process::Command::new(medium_store::extra::home().join("medium")).arg("sync").stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn().ok();
            }
        }
        clock.between("connectors");
        let watching = !self.jobs.is_empty() || self.drawer || self.team;
        if (watching && self.last_side.elapsed() >= Duration::from_secs(1)) || (!self.cursors.is_empty() && self.last_side.elapsed() >= Duration::from_secs(5)) {
            self.refresh_side_tables();
            self.redraw();
        }
        clock.between("side");
        // (self-check) a scripted window the system is not drawing (screen locked, window covered) still runs
        // its script and draws its pictures, which never needed the screen
        if !self.play.is_empty() && self.last_frame.elapsed() >= Duration::from_millis(250) {
            self.frame();
            if self.play_step() {
                el.exit();
            }
        }
        // the kitsune moves at an easy thirty frames a second, and only while it can be seen
        let fox = self.fox_moving && self.fox_shown && self.desk.is_none() && !self.book.open;
        if fox && self.last_frame.elapsed() >= Duration::from_millis(32) {
            self.redraw();
        }
        let now = Instant::now();
        let mut next = now + Duration::from_millis(if fox { 33 } else { 125 });
        if let Some(at) = self.again.get() {
            if at <= now {
                self.again.set(None);
                self.redraw();
            } else {
                next = next.min(at);
            }
        }
        el.set_control_flow(ControlFlow::WaitUntil(next));
    }
}

fn main() {
    // agents are looked for where their installers put them, also when the window was opened from the Finder
    medium_store::extra::widen_path();
    let space = std::env::args().nth(1).unwrap_or_else(|| "origin".into());
    let mut app = match App::new(space) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{}", e.to_json());
            std::process::exit(1);
        }
    };
    let el = EventLoop::new().expect("event loop");
    el.run_app(&mut app).expect("run");
}

#[cfg(test)]
mod tests {
    use super::*;
    use winit::keyboard::SmolStr;

    fn press(buf: &mut String, caret: &mut usize, key: Key, text: Option<&str>, shift: bool) {
        let mut all = false;
        edit_keys(buf, caret, &mut all, &key, text, false, false, shift, true);
    }

    #[test]
    fn the_caret_is_found_in_wrapped_text() {
        // a break at a space stands for that space; a break inside a long word stands for nothing
        assert_eq!(caret_at("one two", "one\ntwo", 5), (1, "t".to_string()));
        assert_eq!(caret_at("abcdefgh", "abcd\nefgh", 6), (1, "ef".to_string()));
        assert_eq!(caret_at("a\nb", "a\nb", usize::MAX), (1, "b".to_string()));
        assert_eq!(caret_at("", "", usize::MAX), (0, String::new()));
    }

    #[test]
    fn typing_moves_with_the_caret_across_lines() {
        let (mut buf, mut caret) = (String::from("hello world"), usize::MAX);
        press(&mut buf, &mut caret, Key::Named(NamedKey::ArrowLeft), None, false);
        press(&mut buf, &mut caret, Key::Character(SmolStr::new("!")), Some("!"), false);
        assert_eq!((buf.as_str(), caret), ("hello worl!d", 11));
        press(&mut buf, &mut caret, Key::Named(NamedKey::Home), None, false);
        press(&mut buf, &mut caret, Key::Named(NamedKey::Enter), None, true);
        assert_eq!((buf.as_str(), caret), ("\nhello worl!d", 1));
        press(&mut buf, &mut caret, Key::Named(NamedKey::ArrowUp), None, false);
        press(&mut buf, &mut caret, Key::Character(SmolStr::new("A")), Some("A"), false);
        assert_eq!(buf, "A\nhello worl!d");
        press(&mut buf, &mut caret, Key::Named(NamedKey::ArrowDown), None, false);
        press(&mut buf, &mut caret, Key::Named(NamedKey::Backspace), None, false);
        assert_eq!(buf, "A\nello worl!d", "down keeps the column, backspace deletes before the caret");
        // Return without shift is left to the caller (it finishes the edit)
        press(&mut buf, &mut caret, Key::Named(NamedKey::Enter), None, false);
        assert!(!buf.contains("\n\n"));
    }
}

#[cfg(test)]
mod badge_tests {
    #[test]
    fn a_badge_says_what_is_happening_in_plain_words() {
        assert_eq!(super::plain("delete crm_small ph_r_header_s, delete crm_small ph_r_header and 8 more"), "tidying up");
        assert_eq!(super::plain("create sales row, use sales t"), "building");
        assert_eq!(super::plain("laying out the deals table"), "laying out the deals table");
        assert_eq!(super::plain("wiring the pipeline chart to the deals the person just imported"), "wiring the pipeline chart to…");
        assert_eq!(super::plain("crm_small/deals.body"), "working");
    }
}

#[cfg(test)]
impl App {
    // Render the same world and live controls together without starting a GPU.
    fn check_layout(&mut self, name:&str, w:f64,h:f64,d:f64)->Rect{
        self.viewport=Some((w*d,h*d,d));
        self.arrived=Instant::now()-Duration::from_secs(2);
        self.step_dock(0.);
        self.rebuild(false);
        // as the window does: what the first drawing asked room for is there in the next
        self.overlays(0.);
        self.rebuild(false);
        let (overlay,_)=self.overlays(0.);
        // the dock (or the home prompt) and Settings are always there, inside the window and apart
        let top=self.presses.iter().find(|(_,p)|matches!(p,Press::Settings)).unwrap().0;
        let input=self.presses.iter().find(|(_,p)|matches!(p,Press::Ask)).unwrap().0;
        assert!(input.x0>=0. && input.x1<=w*d && input.y1<=h*d && input.y0>top.y1,"{name}: {input:?} {top:?}");
        assert!(top.x1<w*d && top.y0>0.,"{name}: {top:?}");
        assert!(self.presses.iter().any(|(_,p)|matches!(p,Press::Book(workspace::Action::Open))),"{name}: the Files tab");
        assert!(overlay.iter().all(|c|!matches!(c,Cmd::Shadow{color,blur,..} if self.light && (color[3]>28 || *blur>12.*d))));
        if let Some(dir)=std::env::var_os("KIT_RENDER_DIR"){
            let t=self.view();
            let k=t.as_coeffs()[0];
            let mut cmds=self.cmds.clone();
            for c in &mut cmds{
                match c {
                    Cmd::Draw(i)=>{
                        i.path=t*&i.path;
                        i.bounds=t.transform_rect_bbox(i.bounds);
                        i.dash*=k;
                        i.fill=i.fill.as_ref().map(|p|p.transformed(t));
                        i.stroke=i.stroke.as_ref().map(|(p,w)|(p.transformed(t),w*k));
                    }
                    Cmd::PushClip(p)|Cmd::Clip(p)=>*p=t*&*p,
                    Cmd::Shadow{rect,radius,blur,..}=>{*rect=t.transform_rect_bbox(*rect);*radius*=k;*blur*=k;}
                    _=>{}
                }
            }
            cmds.extend(overlay);
            let pics=starters::pictures().filter_map(|(n,b)|Some((n,medium_render::decode_png(b)?))).collect();
            let png=medium_render::cpu::png_with(&cmds,Rect::new(0.,0.,w*d,h*d),w as u16,theme_in(&self.world,&self.space,"bg","#fafaf8"),&pics);
            std::fs::write(PathBuf::from(dir).join(format!("{name}.png")),png).unwrap();
        }
        input
    }
    fn tap_setting(&mut self,want:fn(&Press)->bool){
        let at=self.presses.iter().find(|(_,p)|matches!(p,Press::Settings)).unwrap().0.center();
        self.click(at,false);
        let _=self.overlays(0.);
        let at=self.presses.iter().rev().find(|(_,p)|want(p)).expect("a row in Settings").0.center();
        self.click(at,false);
        let _=self.overlays(0.);
    }
    fn check_startup(&mut self){
        let short=self.check_layout("home",1280.,800.,1.);
        let long=(1..=32).map(|n|format!("Line {n:02}  ·  Review this project and its deadlines.")).collect::<Vec<_>>().join("\n");
        self.insert_prompt(&long);
        let tall=self.check_layout("prompt-end",1280.,800.,1.);
        assert!(tall.height()>short.height() && tall.height()<=424.);
        assert_eq!(self.prompt.top,self.prompt.max_scroll());
        let page=self.scrolls.clone();
        let point=self.prompt.area.center();
        assert!(self.scroll_at(point,5000.,true));
        self.check_layout("prompt-start",1280.,800.,1.);
        assert_eq!(self.prompt.top,0.);
        assert!(self.prompt.line(0).starts_with("Line 01"));
        assert!(self.scroll_at(point,400.,true));
        assert!(self.scroll_at(point,-165.,true));
        self.check_layout("prompt-middle",1280.,800.,1.);
        assert!(self.prompt.top>0. && self.prompt.top<self.prompt.max_scroll());
        assert_eq!(self.scrolls,page);
        self.prompt.drag=Some(0.);
        self.prompt.move_thumb(self.prompt.track.y1);
        self.prompt.drag=None;
        assert_eq!(self.prompt.top,self.prompt.max_scroll());
        assert_eq!(self.asking.as_deref(),Some(long.as_str()));
        self.mods=ModifiersState::SUPER;
        self.key_pressed(&Key::Named(NamedKey::ArrowUp),None);
        self.check_layout("prompt-small",520.,420.,2.);
        assert_eq!(self.prompt.top,0.);
        self.mods=ModifiersState::SHIFT;
        self.key_pressed(&Key::Named(NamedKey::Enter),None);
        assert!(self.asking.as_ref().unwrap().starts_with("\nLine 01"));
        self.mods=ModifiersState::empty();
        self.key_pressed(&Key::Named(NamedKey::Escape),None);
        self.check_layout("home",1280.,800.,1.);
        assert!(self.presses.iter().any(|(_,p)|matches!(p,Press::Send)));
        self.key_pressed(&Key::Character("a".into()),Some("a"));
        assert_eq!(self.asking.as_deref(),Some("a"));
        let pos=self.presses.iter().rev().find(|(_,p)|matches!(p,Press::Ask)).unwrap().0.center();
        self.click(pos,false);
        assert_eq!(self.asking.as_deref(),Some("a"));
        self.key_pressed(&Key::Named(NamedKey::Escape),None);
        // Settings holds the theme, edit mode and the rest; its rows answer to a click and to the keys
        self.tap_setting(|p|matches!(p,Press::Theme));
        assert!(!self.light && self.menu.is_none());
        self.check_layout("dark",1280.,800.,1.);
        self.tap_setting(|p|matches!(p,Press::Theme));
        assert!(self.light);
        let settings=self.presses.iter().find(|(_,p)|matches!(p,Press::Settings)).unwrap().0.center();
        self.click(settings,false);
        self.check_layout("settings",1280.,800.,1.);
        // Company records, Activity, Undo, the theme and the AI agent
        assert_eq!(self.menu_rows.len(),5);
        self.key_pressed(&Key::Named(NamedKey::ArrowDown),None);
        self.key_pressed(&Key::Named(NamedKey::ArrowDown),None);
        self.key_pressed(&Key::Named(NamedKey::Enter),None);
        assert!(self.drawer && self.menu.is_none());
        self.check_layout("activity",1280.,800.,1.);
        // a click anywhere outside the activity panel closes it
        self.click(Point::new(200.,400.),false);
        assert!(!self.drawer);
        // the home screen's Settings has no edit mode; an application's dock and Settings do
        self.click(settings,false);
        let _=self.overlays(0.);
        assert!(!self.presses.iter().any(|(_,p)|matches!(p,Press::Edit)));
        self.key_pressed(&Key::Named(NamedKey::Escape),None);
        self.toggle_edit();
        self.check_layout("home-editing",1280.,800.,1.);
        assert!(self.presses.iter().any(|(_,p)|matches!(p,Press::Fold)));
        self.tap_setting(|p|matches!(p,Press::Edit));
        assert!(!self.edit_mode);
        // the first-run choice closes on a click outside it
        self.onboard=true;
        let _=self.overlays(0.);
        self.click(Point::new(20.,400.),false);
        assert!(!self.onboard);
        self.check_layout("compact-home",520.,420.,2.);
        self.scrolls.insert("origin/home".into(),900.);
        self.check_layout("scrolled",520.,420.,2.);
        assert!(self.scrolls["origin/home"]<900.);
        let prompt=self.check_layout("resized",1280.,800.,1.);
        self.click(prompt.center(),false);
        self.check_layout("resized-edit",1280.,800.,1.);
        self.key_pressed(&Key::Named(NamedKey::Escape),None);
        assert!(self.presses.iter().any(|(_,p)|matches!(p,Press::Send)));
        self.scrolls.clear();
        self.arrive("plan".into());
        let r=self.check_layout("capital",1280.,800.,1.);
        // under an application the dock folds to its tabs and opens again, keeping what was typed
        assert!(self.presses.iter().any(|(_,p)|matches!(p,Press::Send)) && self.presses.iter().any(|(_,p)|matches!(p,Press::Edit)));
        self.asking=Some("keep this".into());
        let fold=self.presses.iter().find(|(_,p)|matches!(p,Press::Fold)).unwrap().0.center();
        self.click(fold,false);
        let folded=self.check_layout("folded",1280.,800.,1.);
        assert!(folded.height()<r.height()/2. && self.asking.is_none() && !self.presses.iter().any(|(_,p)|matches!(p,Press::Send)));
        // both the Home tab and the kitsune at the top lead home
        assert_eq!(self.presses.iter().filter(|(r,p)|matches!(p,Press::Go(s) if s=="origin") && (r.y0<60. || r.y0>700.)).count(),2);
        self.click(folded.center(),false);
        assert_eq!(self.asking.as_deref(),Some("keep this"));
        self.key_pressed(&Key::Named(NamedKey::Escape),None);
        let fold=self.presses.iter().find(|(_,p)|matches!(p,Press::Fold)).unwrap().0.center();
        let _=self.check_layout("folded-again",1280.,800.,1.);
        let fold=self.presses.iter().find(|(_,p)|matches!(p,Press::Fold)).map_or(fold,|f|f.0.center());
        self.click(fold,false);
        assert!(self.dock_open);
        self.key_pressed(&Key::Named(NamedKey::Escape),None);
        let r=self.check_layout("capital",1280.,800.,1.);
        self.click(r.center(),false);
        assert_eq!(self.asking.as_deref(),Some(""));
        self.check_layout("expanded",900.,540.,2.);
        self.key_pressed(&Key::Named(NamedKey::Escape),None);
        self.check_layout("compact-app",520.,420.,2.);
        self.mods=ModifiersState::SUPER;
        let pasted="Café · São Paulo\nBuild an app. ".repeat(24);
        clip_set(&pasted);
        self.key_pressed(&Key::Character("v".into()),None);
        assert_eq!(self.asking.as_ref(),Some(&pasted));
        self.check_layout("prompt-in-app",1280.,800.,1.);
        assert!(self.scroll_at(self.prompt.area.center(),5000.,true));
        self.check_layout("prompt-in-app-start",1280.,800.,1.);
        assert_eq!(self.prompt.top,0.);
        self.click(Point::new(self.prompt.area.x0+1.,self.prompt.area.y0+2.),false);
        assert_eq!(self.prompt.caret,0);
        self.key_pressed(&Key::Character("a".into()),None);
        clip_set("Another prompt");
        self.key_pressed(&Key::Character("v".into()),None);
        assert_eq!(self.asking.as_deref(),Some("Another prompt"));
        self.key_pressed(&Key::Character("x".into()),None);
        assert_eq!(clip_get(),"Another prompt");
        assert_eq!(self.asking.as_deref(),Some(""));
        self.key_pressed(&Key::Character("v".into()),None);
        assert_eq!(self.asking.as_deref(),Some("Another prompt"));
        clip_set("old");
        self.key_pressed(&Key::Character("c".into()),None);
        assert_eq!(clip_get(),"Another prompt");
        self.mods=ModifiersState::empty();
        self.key_pressed(&Key::Named(NamedKey::Escape),None);
        self.arrive("origin".into());
        self.check_layout("back-home",900.,540.,2.);
        // A returning user can have a fully customized home without the stock prompt.
        let saved=self.world.clone();
        self.world.spaces.get_mut("origin").unwrap().as_object_mut().unwrap().clear();
        self.check_layout("custom-home",900.,540.,1.);
        assert!(self.presses.iter().any(|(_,p)|matches!(p,Press::Send)));
        self.world=saved;
        self.viewport=None;
        self.rebuild(false);
    }
}

impl App {
    fn collect_results(&mut self){
        let mut finished = vec![];
        self.jobs.retain_mut(|j| match j.child.try_wait() {
            Ok(Some(status)) => {
                finished.push((j.report.as_ref().and_then(result::ask_id).unwrap_or(-1), j.agent.clone(), status.success(),j.report.take().and_then(result::parse),j.space.clone(),j.source.clone(),std::mem::take(&mut j.links)));
                false
            }
            _ => true,
        });
        for (id, agent, success,report,destination,source,links) in finished {
            let ok=success && report.as_ref().is_none_or(|r|r["finished"]!=false);
            let why=report.as_ref().and_then(|r|r["message"].as_str()).map(str::to_string);
            if !ok && id>0 {
                let _ = self.store.set_ask(id, "failed", &agent);
            }
            // a suggestion whose request failed comes back, so the person can try it again
            if let Some(sug) = self.taken.take().filter(|_| !ok) {
                self.store.close_suggestion(sug, "open");
                self.refresh_side_tables();
            }
            if let Some(r)=report.filter(|r|ok && r["mode"].is_string()){
                self.show_result(&r,&destination,&source);
                let target=r["space"].as_str().unwrap_or(&destination);
                for link in links{
                    if self.store.link_file(target,&link).is_err(){self.say("The result is ready. Could not keep the file link.");}
                }
                if self.book.open{self.open_book();}
                self.redraw();
                continue
            }
            self.say(match (ok, why) {
                (true, _) => format!("{} has finished.", nice(&agent)),
                (false, Some(w)) => format!("The request could not be built: {w}"),
                (false, None) => format!("{} stopped before finishing. Check Activity and retry.",nice(&agent)),
            });
            self.redraw();
        }
    }
}
