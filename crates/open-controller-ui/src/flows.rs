//! The window driven as a person would, by keys, on GPUI's test platform: no screen, no
//! resident process, the example controllers of `--demo`.

use crate::ui::{MainView, Screen, Tab};
use crate::{Model, text_field, ui};
use gpui::{AppContext, Entity, FocusHandle, Focusable, Modifiers, TestAppContext, VisualTestContext, px, size};
use open_controller_core::PadKey;
use open_controller_core::binding::{Action, Chord, Step, modifier};
use open_controller_core::extras::LEFT_PADDLE1;
use open_controller_core::ipc::ToTray;
use open_controller_core::mapping::RawInput;
use open_controller_core::unlisted;

const PAD: PadKey = PadKey::Slot(1);

fn open(cx: &mut TestAppContext) -> (Entity<MainView>, &mut VisualTestContext) {
    cx.update(|cx| {
        text_field::bind_keys(cx);
        ui::bind_keys(cx);
    });
    let model = cx.new(|_| Model::demo());
    cx.add_window_view(|window, cx| MainView::new(model, window, cx))
}

/// The open controller's page, its first paddle's editor open on `tab`, listening for keys.
fn listen(view: &Entity<MainView>, tab: Tab, cx: &mut VisualTestContext) {
    view.update_in(cx, |v, window, cx| {
        v.open(PAD, cx);
        let pad = v.pad(PAD, cx).unwrap();
        v.edit(&pad, LEFT_PADDLE1, cx);
        let e = v.page.editor.as_mut().unwrap();
        e.tab = tab;
        e.recording = true;
        v.focus.focus(window, cx);
        cx.notify();
    });
    cx.run_until_parked();
}

fn assigned(view: &Entity<MainView>, cx: &mut VisualTestContext) -> Option<Action> {
    view.update(cx, |v, cx| v.pad(PAD, cx).unwrap().profiles.active().bindings.get(&LEFT_PADDLE1).cloned())
}

fn focused(cx: &mut VisualTestContext) -> Option<FocusHandle> {
    cx.update(|window, cx| window.focused(cx))
}

#[gpui::test]
fn escape_leaves_a_controllers_page(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    view.update(cx, |v, cx| v.open(PAD, cx));
    cx.run_until_parked();
    assert!(view.read_with(cx, |v, _| v.on_page(PAD)));
    cx.simulate_keystrokes("escape");
    assert!(view.read_with(cx, |v, _| v.screen == Screen::Home));
}

#[gpui::test]
fn escape_closes_the_editor_before_the_page(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    listen(&view, Tab::Key, cx);
    cx.simulate_keystrokes("escape");
    view.read_with(cx, |v, _| assert!(v.page.editor.as_ref().is_some_and(|e| !e.recording), "stops listening first"));
    cx.simulate_keystrokes("escape");
    view.read_with(cx, |v, _| assert!(v.on_page(PAD) && v.page.editor.is_none()));
    cx.simulate_keystrokes("escape");
    assert!(view.read_with(cx, |v, _| v.screen == Screen::Home));
}

#[gpui::test]
fn a_key_pressed_while_listening_is_assigned(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    listen(&view, Tab::Key, cx);
    cx.simulate_keystrokes("ctrl-k");
    let Some(Action::Keys(Chord { mods, key })) = assigned(&view, cx) else { panic!("no key assigned") };
    assert_eq!((mods, key), (modifier::CTRL, 0x4B));
    assert!(view.read_with(cx, |v, _| v.page.editor.as_ref().is_some_and(|e| !e.recording)), "one key, then done");
}

#[gpui::test]
fn ctrl_let_go_of_alone_is_assigned_as_a_key(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    listen(&view, Tab::Key, cx);
    cx.simulate_modifiers_change(Modifiers { control: true, ..Modifiers::default() });
    assert_eq!(assigned(&view, cx), None, "not while it is held: it may be a shortcut");
    cx.simulate_modifiers_change(Modifiers::default());
    assert_eq!(assigned(&view, cx), Some(Action::Keys(Chord { mods: modifier::CTRL, key: 0 })));
    assert!(view.read_with(cx, |v, _| v.page.editor.as_ref().is_some_and(|e| !e.recording)), "one key, then done");
}

#[gpui::test]
fn a_shortcut_in_a_macro_leaves_no_modifier_step_behind(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    listen(&view, Tab::Macro, cx);
    let ctrl = Modifiers { control: true, ..Modifiers::default() };
    cx.simulate_modifiers_change(ctrl);
    cx.simulate_keystrokes("ctrl-a");
    cx.simulate_modifiers_change(Modifiers::default());
    // Then Ctrl alone.
    cx.simulate_modifiers_change(ctrl);
    cx.simulate_modifiers_change(Modifiers::default());
    let Some(Action::Macro(steps)) = assigned(&view, cx) else { panic!("no macro assigned") };
    let keys: Vec<Chord> = steps.iter().filter_map(|s| if let Step::Keys(c) = s { Some(*c) } else { None }).collect();
    assert_eq!(keys, [Chord { mods: modifier::CTRL, key: 0x41 }, Chord { mods: modifier::CTRL, key: 0 }]);
}

#[gpui::test]
fn tab_is_recorded_into_a_macro_rather_than_moving_on(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    listen(&view, Tab::Macro, cx);
    let before = focused(cx);
    cx.simulate_keystrokes("a tab");
    let Some(Action::Macro(steps)) = assigned(&view, cx) else { panic!("no macro assigned") };
    let keys: Vec<u16> = steps.iter().filter_map(|s| if let Step::Keys(c) = s { Some(c.key) } else { None }).collect();
    assert_eq!(keys, [0x41, 0x09]);
    assert_eq!(focused(cx), before, "the focus stayed where it was");
}

#[gpui::test]
fn escape_closes_the_profile_menu(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    view.update_in(cx, |v, window, cx| {
        v.open(PAD, cx);
        v.page.profile_menu = Some(Default::default());
        v.scopes.profile_menu.focus(window, cx);
        cx.notify();
    });
    cx.run_until_parked();
    cx.simulate_keystrokes("escape");
    view.read_with(cx, |v, _| assert!(v.on_page(PAD) && v.page.profile_menu.is_none()));
    // With the focus anywhere else on the page too.
    view.update_in(cx, |v, window, cx| {
        v.page.profile_menu = Some(Default::default());
        v.focus.focus(window, cx);
        cx.notify();
    });
    cx.run_until_parked();
    cx.simulate_keystrokes("escape");
    view.read_with(cx, |v, _| assert!(v.on_page(PAD) && v.page.profile_menu.is_none()));
}

#[gpui::test]
fn tab_moves_across_the_buttons_and_back(cx: &mut TestAppContext) {
    let (_view, cx) = open(cx);
    let root = focused(cx);
    cx.simulate_keystrokes("tab");
    let first = focused(cx);
    cx.simulate_keystrokes("tab");
    let second = focused(cx);
    assert!(first.is_some() && first != root && second.is_some() && second != first);
    cx.simulate_keystrokes("shift-tab");
    assert_eq!(focused(cx), first);
}

#[gpui::test]
fn tab_stays_in_the_report(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    view.update_in(cx, |v, window, cx| {
        v.open(PAD, cx);
        v.open_report(PAD, false, window, cx);
    });
    cx.run_until_parked();
    let field = view.read_with(cx, |v, cx| v.report.as_ref().unwrap().model.focus_handle(cx));
    assert_eq!(focused(cx), Some(field));
    let mut seen = Vec::new();
    for _ in 0..12 {
        cx.simulate_keystrokes("tab");
        let inside = view.update_in(cx, |v, window, cx| v.scopes.report.contains_focused(window, cx));
        assert!(inside, "Tab left the report");
        let now = focused(cx).unwrap();
        if !seen.contains(&now) {
            seen.push(now);
        }
    }
    assert!(seen.len() >= 3, "the report's fields and buttons take turns");
    cx.simulate_keystrokes("escape");
    assert!(view.read_with(cx, |v, _| v.report.is_none() && v.on_page(PAD)));
}

#[gpui::test]
fn the_eye_hides_a_controller_and_brings_it_back(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    cx.simulate_resize(size(px(900.), px(1400.)));
    let click = |selector: &'static str, cx: &mut VisualTestContext| {
        cx.run_until_parked();
        let at = cx.debug_bounds(selector).unwrap_or_else(|| panic!("no {selector} on the screen")).center();
        cx.simulate_click(at, Modifiers::default());
        cx.run_until_parked();
    };
    let hidden = |cx: &mut VisualTestContext| {
        view.read_with(cx, |v, cx| {
            assert!(v.screen == Screen::Home, "the eye does not open the controller's page");
            let m = v.model.read(cx);
            m.snapshot.pads.iter().filter(|p| m.unlisted.has(p)).map(|p| p.key).collect::<Vec<_>>()
        })
    };
    cx.run_until_parked();
    let first = view.read_with(cx, |v, cx| v.model.read(cx).snapshot.pads[0].key);
    assert!(cx.debug_bounds("hidden").is_none(), "no button while none is hidden");
    click("eye-0", cx);
    assert_eq!(hidden(cx), [first]);
    assert!(cx.debug_bounds("eye-0").is_none(), "off the screen");
    click("hidden", cx);
    click("eye-0", cx);
    assert_eq!(hidden(cx), []);
    assert!(cx.debug_bounds("hidden").is_none());
}

#[gpui::test]
fn a_report_tells_the_other_controllers_and_which_are_hidden_in_the_window(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    let report = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        view.update(cx, |v, cx| v.report_text(cx))
    };
    view.update_in(cx, |v, window, cx| v.open_report(PAD, false, window, cx));
    let text = report(cx);
    assert!(text.contains("\nHidden in the window: no\n"), "{text}");
    let others = text.split("== Other controllers connected\n").nth(1).unwrap().split("\n\n").next().unwrap().to_string();
    assert_eq!(others.lines().count(), 7, "every one but the reported: {others}");
    assert!(!others.contains("8BitDo Ultimate 2 Wireless") && !others.contains("hidden in the window: yes"), "{others}");
    let keys = view.read_with(cx, |v, cx| {
        let pads = &v.model.read(cx).snapshot.pads;
        [PAD, PadKey::Device(7)].map(|k| unlisted::key(pads.iter().find(|p| p.key == k).unwrap()))
    });
    view.update(cx, |v, cx| keys.map(|key| v.send(ToTray::Unlist { key, off: true }, cx)));
    let text = report(cx);
    assert!(text.contains("\nHidden in the window: yes, by the user\n"), "{text}");
    let xbox = text.lines().find(|l| l.starts_with("045e:0b13 ")).unwrap();
    assert!(xbox.ends_with("hidden from games: no · hidden in the window: yes, by the user"), "{xbox}");
}

#[gpui::test]
fn a_report_tells_buttons_that_one_press_sends_together(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    view.update_in(cx, |v, window, cx| v.open_report(PAD, false, window, cx));
    cx.run_until_parked();
    let text = view.update(cx, |v, cx| {
        let mut pad = v.report.as_ref().unwrap().pad.clone();
        // b2 alone, then b4 joining it, then both let go and sent by one press, twice.
        for buttons in [0, 1 << 2, 1 << 2 | 1 << 4, 0, 1 << 2 | 1 << 4, 0, 1 << 2 | 1 << 4] {
            pad.raw = Some(RawInput { buttons, ..Default::default() });
            v.report.as_mut().unwrap().observe(&pad);
        }
        v.report_text(cx)
    });
    let told: Vec<&str> = text.lines().filter(|l| l.starts_with("Went down at the same moment")).collect();
    assert_eq!(told, ["Went down at the same moment: b2 + b4"], "once, and not two pressed one after the other");
}
