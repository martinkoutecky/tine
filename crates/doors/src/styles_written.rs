//! The user writes his styles inside Tine (chapter 17): those of the graph, which the one writer saves, and those of this device, which hold
//! in all graphs. What he has typed lies on this device first, and goes only once their file is known to hold it.
use crate::windows::ToWindow;
use authority::{Running, StylesSaved};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use store::outside;
use ts_rs::TS;

/// Of this device, for all graphs, in the folder of its settings.
const FILE: &str = "styles.css";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum StylesOf {
    Graph,
    Device,
}

/// What is typed: in the place of `from` the file is to hold `to`. `null`: there is no file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct StylesTyped {
    pub from: Option<String>,
    pub to: String,
}

/// For who opens them to write.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
pub struct StylesHeld {
    pub of: StylesOf,
    /// What the file holds.
    pub text: Option<String>,
    /// Typed before, and not in the file yet.
    pub typed: Option<StylesTyped>,
    /// The file can't be read, for this reason: nothing can be written over it.
    pub unread: Option<String>,
}

/// What came of something typed. Until it is `Saved`, it lies on this device.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
pub enum StylesWent {
    /// The file holds this.
    Saved(String),
    /// A bracket or a quote is still open: it is saved once that is closed.
    Open,
    /// Another program was first: the file holds this.
    Changed(Option<String>),
    /// It can't be written now, for this reason; that is tried again.
    Waits(String),
}

#[derive(Default)]
struct State {
    typed: Option<StylesTyped>,
    /// Somebody sees to it that the last one typed is saved.
    is_saving: bool,
    /// Who still has the one in his hands means the other.
    last: Option<(Option<String>, String)>,
}

/// Those of one graph.
pub(crate) struct Written {
    graph: Running,
    drawers: PathBuf,
    state: Mutex<State>,
}

/// Under which name it lies in the drawer of the graph.
const TYPED: &str = "styles-typed";

impl Written {
    pub(crate) fn of(graph: Running, drawers: PathBuf) -> Arc<Self> {
        let typed = graph.own().remembered(TYPED).and_then(|bytes| serde_json::from_slice(&bytes).ok());
        Arc::new(Written { graph, drawers, state: Mutex::new(State { typed, ..State::default() }) })
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// From an earlier time, and not in the file.
    pub(crate) fn lies(&self) -> bool {
        self.state().typed.is_some()
    }

    fn keeps(&self, state: &mut State, typed: Option<StylesTyped>) {
        let bytes = serde_json::to_vec(&typed).expect("plain words");
        let _ = self.graph.own().remember(TYPED, &bytes); // the window has it, too
        state.typed = typed;
    }

    pub(crate) fn held(&self, of: StylesOf) -> StylesHeld {
        let text = match of {
            StylesOf::Device => of_this_device(&self.drawers).map_err(|e| e.to_string()),
            StylesOf::Graph => self.graph_holds(),
        };
        let (text, unread) = text.map_or_else(|why| (None, Some(why)), |text| (text, None));
        let mut state = self.state();
        if of == StylesOf::Graph
            && !state.is_saving
            && state.typed.as_ref().is_some_and(|typed| text.as_ref() == Some(&typed.to))
        {
            self.keeps(&mut state, None); // Tine ended before it heard so
        }
        let typed = state.typed.clone().filter(|_| of == StylesOf::Graph);
        StylesHeld { of, text, typed, unread }
    }

    fn graph_holds(&self) -> Result<Option<String>, String> {
        for _ in 0..20 {
            if let Some(bytes) = self.graph.styles().map_err(|e| e.to_string())? {
                return bytes.map(|bytes| String::from_utf8(bytes.to_vec()).map_err(|e| e.to_string())).transpose();
            }
            thread::sleep(std::time::Duration::from_millis(50)); // it changes just now
        }
        Err(std::io::Error::from(std::io::ErrorKind::WouldBlock).to_string())
    }

    /// He takes what the file holds, and lets go of his own.
    pub(crate) fn gives_up(&self) {
        let mut state = self.state();
        self.keeps(&mut state, None);
    }

    /// Of this device: it is done when this returns, or it is as it was.
    pub(crate) fn of_device_is(&self, typed: &StylesTyped) -> StylesWent {
        if !crate::styles::is_whole(&typed.to) {
            return StylesWent::Open;
        }
        match of_this_device(&self.drawers) {
            Ok(text) if text != typed.from && text.as_ref() != Some(&typed.to) => StylesWent::Changed(text),
            Ok(_) => outside::set_device_file(&self.drawers, FILE, typed.to.as_bytes())
                .map_or_else(|why| StylesWent::Waits(why.to_string()), |()| StylesWent::Saved(typed.to.clone())),
            Err(why) => StylesWent::Waits(why.to_string()),
        }
    }

    /// Of the graph. One save at a time: what is typed meanwhile follows it.
    pub(crate) fn of_graph_is(self: &Arc<Self>, mut typed: StylesTyped, tells: Sender<ToWindow>) {
        let mut state = self.state();
        if let Some((from, to)) = &state.last
            && typed.from == *from
        {
            typed.from = Some(to.clone());
        }
        self.keeps(&mut state, Some(typed));
        if !std::mem::replace(&mut state.is_saving, true) {
            let own = self.clone();
            thread::spawn(move || own.saves(&|went| drop(tells.send(ToWindow::StylesWent(StylesOf::Graph, went)))));
        }
    }

    fn saves(&self, tell: &impl Fn(StylesWent)) {
        loop {
            let mut state = self.state();
            let Some(StylesTyped { from, to }) = state.typed.clone() else {
                state.is_saving = false;
                return;
            };
            if !crate::styles::is_whole(&to) {
                state.is_saving = false;
                drop(state);
                return tell(StylesWent::Open);
            }
            drop(state);
            let mut end = None;
            for said in self.graph.save_styles(from.clone(), Some(to.clone())) {
                match said {
                    StylesSaved::Waits(why) => tell(StylesWent::Waits(why)),
                    other => {
                        end = Some(other);
                        break;
                    }
                }
            }
            let mut state = self.state();
            match end {
                Some(StylesSaved::Yes) => {
                    state.last = Some((from.clone(), to.clone()));
                    let newer = state.typed.clone().filter(|typed| typed.to != to);
                    let is_done = newer.is_none();
                    let newer = newer.map(|typed| StylesTyped {
                        from: if typed.from == from { Some(to.clone()) } else { typed.from },
                        ..typed
                    });
                    self.keeps(&mut state, newer);
                    state.is_saving = !is_done;
                    drop(state);
                    tell(StylesWent::Saved(to));
                    if is_done {
                        return;
                    }
                }
                Some(StylesSaved::Changed(holds)) => {
                    (state.is_saving, state.last) = (false, None);
                    drop(state);
                    return tell(StylesWent::Changed(holds.map(|bytes| String::from_utf8_lossy(&bytes).into_owned())));
                }
                _ => {
                    state.is_saving = false; // the graph was let go; it lies here
                    return;
                }
            }
        }
    }

    /// The file, for the program he has for it; with the first wish it is made.
    pub(crate) fn file(&self, of: StylesOf, folder: &Path) -> Result<PathBuf, String> {
        match of {
            StylesOf::Graph => {
                if self.graph_holds()?.is_none() {
                    let made = self.graph.save_styles(None, Some(String::new())).recv();
                    if let Ok(StylesSaved::Waits(why)) = made {
                        return Err(why);
                    }
                }
                Ok(folder.join(authority::STYLES))
            }
            StylesOf::Device => {
                let why = |e: std::io::Error| e.to_string();
                if of_this_device(&self.drawers).map_err(why)?.is_none() {
                    outside::set_device_file(&self.drawers, FILE, b"").map_err(why)?;
                }
                Ok(self.drawers.join(FILE))
            }
        }
    }
}

/// `None`: he has written none.
pub(crate) fn of_this_device(drawers: &Path) -> std::io::Result<Option<String>> {
    let text = |bytes| String::from_utf8(bytes).map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e));
    outside::device_file(drawers, FILE)?.map(text).transpose()
}
