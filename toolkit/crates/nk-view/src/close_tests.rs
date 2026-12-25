// SPDX-License-Identifier: LGPL-3.0-or-later
//! Opt-in toplevel close tests driven by toolkit/harness/close-check.py.
use crate::dialogs::{Dialog, DialogAnswer, DialogContent};
use crate::testing::window;
use crate::{
    Activated, ActivationRequest, CloseRequest, Entry, Node, Spacer, Value, Window, WindowContent,
    WindowModel, WindowOptions, WindowStyle,
};
use nk_wayland::{Application, Event, Frame, Material, Options, Painted, Result, Surface};
use std::time::Instant;

fn page(_: &Window) -> WindowContent {
    WindowContent {
        sidebar: Spacer::new("unused").into(),
        content: Entry::new("note", "Note", "edit", "pending draft").into(),
        title: "Parent".into(),
        header: None,
        can_back: false,
        can_forward: false,
        foot: None,
    }
}

fn dialog() -> Dialog {
    Dialog {
        title: "Question".into(),
        close_label: "Close".into(),
        buttons: vec![],
    }
}

#[derive(Default)]
struct Question {
    parent: Option<CloseRequest>,
    finish_parent: bool,
    attempts: usize,
}

impl DialogContent for Question {
    fn content(&mut self, _: &Window) -> Node {
        Entry::new("answer", "Answer", "answer", "unsaved").into()
    }
    fn activated(&mut self, _: Activated) -> Result<()> {
        Ok(())
    }
    fn respond(&mut self, answer: &DialogAnswer, button: Option<&str>) -> Result<bool> {
        assert_eq!(answer, &DialogAnswer::Cancel);
        assert!(button.is_none());
        self.attempts += 1;
        if self.finish_parent {
            self.parent.take().unwrap().accept();
        }
        eprintln!("CHILD_CANCEL {}", self.attempts);
        Ok(self.attempts > 1)
    }
}

struct Parent {
    host: Window,
    asked: bool,
    finish_parent: bool,
    independent: bool,
}

impl Application for Parent {
    fn close_requested(&mut self, request: CloseRequest, surface: &mut Surface) -> Result<()> {
        if self.asked {
            eprintln!("PARENT_ACCEPT");
            request.accept();
            return Ok(());
        }
        self.asked = true;
        eprintln!("PARENT_ASK");
        if self.independent {
            request.cancel();
            eprintln!("PARENT_CANCEL");
            return Ok(());
        }
        let mut question = Question {
            parent: Some(request),
            finish_parent: self.finish_parent,
            attempts: 0,
        };
        let answer =
            self.host
                .run_dialog(surface, &"note".into(), dialog(), &mut question, page)?;
        assert_eq!(answer, DialogAnswer::Cancel);
        if self.finish_parent {
            assert!(surface.is_closed());
            assert_eq!(question.attempts, 1);
            eprintln!("PARENT_FINAL");
        } else {
            assert!(!surface.is_closed());
            assert_eq!(question.attempts, 2);
            question.parent.unwrap().cancel();
            eprintln!("PARENT_CANCEL");
        }
        Ok(())
    }

    fn event(&mut self, event: Event, surface: &mut Surface) -> Result<()> {
        if self.independent && matches!(&event, Event::Key(key) if key.sym == 0xff0d) {
            let mut question = Question::default();
            let answer =
                self.host
                    .run_dialog(surface, &"note".into(), dialog(), &mut question, page)?;
            assert_eq!(answer, DialogAnswer::Cancel);
            assert_eq!(question.attempts, 2);
            assert!(!self.asked && !surface.is_closed());
            eprintln!("CHILD_DONE");
            return Ok(());
        }
        self.host.event(event, surface)?;
        self.host.commit(surface, page)
    }
    fn paint(&mut self, frame: Frame) -> Result<Painted> {
        self.host.paint(frame)
    }
    fn material(&self) -> Option<Material> {
        self.host.material()
    }
}

#[derive(Default)]
struct Note {
    draft: String,
    pending: Option<CloseRequest>,
    cancelled: bool,
}

impl WindowModel for Note {
    fn content(&self, _: &WindowStyle) -> Node {
        Entry::new("note", "Note", "edit", &self.draft)
            .submit("keep")
            .into()
    }
    fn activate(&mut self, action: Activated, _: &mut ActivationRequest<'_>) -> bool {
        if action.action == "keep" {
            self.pending.take().unwrap().cancel();
            self.cancelled = true;
            eprintln!("KEEP {}", self.draft);
        } else if let Some(Value::Text(text)) = action.value {
            self.draft = text;
            eprintln!("EDIT {}", self.draft);
        }
        true
    }
    fn close_requested(&mut self, request: CloseRequest) {
        assert!(self.pending.is_none());
        if self.cancelled {
            assert_eq!(self.draft, "ab");
            eprintln!("ACCEPT {}", self.draft);
            request.accept();
        } else {
            assert_eq!(self.draft, "a");
            eprintln!("ASK {}", self.draft);
            self.pending = Some(request);
        }
    }
}

struct Owner(std::rc::Rc<std::cell::RefCell<crate::AuxiliaryWindow>>);

impl WindowModel for Owner {
    fn content(&self, _: &WindowStyle) -> Node {
        Entry::new("owner", "Owner", "edit", "")
            .submit("inspect")
            .into()
    }
    fn activate(&mut self, action: Activated, request: &mut ActivationRequest<'_>) -> bool {
        if action.action == "inspect" {
            self.0
                .borrow_mut()
                .present(request, "Inspector", (440, 320), Note::default)
                .unwrap();
        }
        false
    }
}

// Keep both the handle and the process alive after the owning Surface disappears.
// An unparented child or a child relying on handle drop alone would hang here.
fn owner_exit() {
    let child = std::rc::Rc::new(std::cell::RefCell::new(crate::AuxiliaryWindow::default()));
    crate::run_window(
        WindowOptions::new("nk-close-test", "Owner", (540, 380)),
        |_| Ok(Owner(child.clone())),
    )
    .unwrap();
    let start = Instant::now();
    loop {
        if let Some(result) = child.borrow_mut().poll() {
            result.unwrap();
            eprintln!("AUXILIARY_ENDED");
            return;
        }
        assert!(start.elapsed().as_secs() < 5, "orphaned auxiliary");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

#[test]
#[ignore = "requires toolkit/harness/close-check.py in a private Hyalo session"]
fn toplevel_close() {
    let runtime =
        std::path::PathBuf::from(std::env::var_os("NK_HARNESS_RUN").unwrap()).join("runtime");
    assert_eq!(
        std::env::var_os("XDG_RUNTIME_DIR").as_deref(),
        Some(runtime.as_os_str())
    );
    assert!(std::env::var_os("WAYLAND_SOCKET").is_some());
    let case = std::env::var("NK_CLOSE_CASE").unwrap();
    if case == "auxiliary" {
        return owner_exit();
    }
    if case == "model" {
        return crate::run_window(
            WindowOptions::new("nk-close-test", "Note", (540, 380)),
            |_| Ok(Note::default()),
        )
        .unwrap();
    }
    let options = Options {
        app_id: "nk-close-test",
        title: "Parent",
        size: (540, 380),
        material: true,
        map: true,
        require_material: None,
    };
    let mut host = window();
    if case == "standalone" {
        let mut question = Question::default();
        let answer = dialog()
            .run_parentless(host, options, None, &mut question)
            .unwrap();
        assert_eq!(answer, DialogAnswer::Cancel);
        assert_eq!(question.attempts, 2);
        return;
    }
    host.show(page(&host));
    let result = nk_wayland::run(
        Parent {
            host,
            asked: false,
            finish_parent: case == "final",
            independent: case == "independent",
        },
        options,
        Instant::now(),
    );
    if case == "loss" {
        eprintln!("SHARED_LOSS {}", result.unwrap_err());
    } else {
        result.unwrap();
    }
}
