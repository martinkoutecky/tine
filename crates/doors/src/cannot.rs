//! Tine can't begin: what whoever started it is told, in the language of the system, as his settings may be what can't be read.
use crate::device::system_language;
use crate::words;

pub enum Cannot {
    /// What draws our pages is not there: WebView2, WebKitGTK.
    NoEngine,
    OldEngine {
        has: String,
        needs: String,
    },
    /// Nothing could be opened, or no window could be made; what was said of it.
    Start(String),
    Window(String),
}

impl Cannot {
    /// What is so, and what he can do.
    pub fn says(&self) -> [String; 2] {
        let lang = system_language();
        match self {
            Cannot::NoEngine if cfg!(windows) => [words::cannot_no_engine(lang), words::cannot_get_web_view(lang)],
            Cannot::NoEngine => [words::cannot_no_engine(lang), words::cannot_get_web_kit(lang)],
            Cannot::OldEngine { has, needs } => {
                [words::cannot_old_engine(lang, needs, has), words::cannot_newer_system(lang)]
            }
            Cannot::Start(why) => [words::cannot_start(lang), why.clone()],
            Cannot::Window(why) => [words::cannot_window(lang), why.clone()],
        }
    }
}
