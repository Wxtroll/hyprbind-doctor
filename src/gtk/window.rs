//! La ventana: el teclado arriba y, debajo, los problemas y el detalle de lo elegido.

use adw::gtk;
use adw::gtk::{Align, Orientation, accessible, gio, glib};
use adw::prelude::*;
use hyprbind_doctor::output::{self, VERSION, View, overview, tidy};
use hyprbind_doctor::text::{self, Lang};
use hyprbind_doctor::{
    Action, Analysis, Bind, Board, COLUMNS, Cap, Diagnostic, Key, Loc, Severity, Slot, analyze, board, forum_report,
    held, keys, layout, locate,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// Lo que se ve en el detalle.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Selection {
    Nothing,
    /// Una tecla del dibujo, por su posición.
    Key(usize),
    /// Una tecla que no está en el dibujo, y su submapa.
    Other(String, String),
    /// Un problema del análisis, por su posición.
    Problem(usize),
}

struct State {
    analysis: Analysis,
    keys: Vec<Key>,
    mods: u32,
    selection: Selection,
}

struct Window {
    lang: Lang,
    /// Copiar el informe. Desactivada si no hay ninguno.
    copy: gio::SimpleAction,
    title: adw::WindowTitle,
    banner: adw::Banner,
    toasts: adw::ToastOverlay,
    pages: gtk::Stack,
    failure: adw::StatusPage,
    heading: gtk::Label,
    count: gtk::Label,
    keyboard: gtk::Grid,
    /// Título y botones de lo que no está en el dibujo.
    others_group: gtk::Box,
    others: adw::WrapBox,
    problems: gtk::Box,
    detail: gtk::Box,
    /// Los botones del dibujo, en el mismo orden que las teclas, con su contador.
    caps: RefCell<Vec<(gtk::ToggleButton, gtk::Label)>>,
    /// Los botones de lo que no está en el dibujo.
    shown_others: RefCell<Vec<(Selection, gtk::ToggleButton)>>,
    state: RefCell<Option<State>>,
    loading: Cell<bool>,
}

pub fn open(app: &adw::Application, lang: Lang) {
    let ui = Rc::new(Window {
        lang,
        copy: gio::SimpleAction::new("copy", None),
        title: adw::WindowTitle::new("HyprBind Doctor", ""),
        banner: adw::Banner::new(lang.pick(
            "La configuración no se leyó entera: puede faltar información",
            "The configuration was not read whole: information may be missing",
        )),
        toasts: adw::ToastOverlay::new(),
        pages: gtk::Stack::new(),
        failure: adw::StatusPage::builder().icon_name("dialog-warning-symbolic").build(),
        heading: label("", &["title-2"]),
        count: label("", &["dim-label"]),
        keyboard: gtk::Grid::builder().column_homogeneous(true).row_spacing(6).build(),
        others_group: column(8),
        others: adw::WrapBox::builder().child_spacing(6).line_spacing(6).build(),
        problems: column(10),
        detail: column(12),
        caps: RefCell::default(),
        shown_others: RefCell::default(),
        state: RefCell::default(),
        loading: Cell::default(),
    });
    ui.failure.set_title(lang.pick("No se pudo revisar la configuración", "The configuration could not be checked"));
    ui.detail.add_css_class("card");
    ui.detail.add_css_class("detail");

    let reload = gtk::Button::with_label(lang.pick("Volver a revisar", "Check again"));
    reload.set_action_name(Some("win.reload"));
    reload.set_tooltip_text(Some("F5"));
    let copy = gtk::Button::with_label(lang.pick("Copiar informe", "Copy report"));
    copy.set_action_name(Some("win.copy"));
    copy.set_tooltip_text(Some("Ctrl+Shift+C"));
    let header = adw::HeaderBar::builder().title_widget(&ui.title).build();
    ui.copy.set_enabled(false);
    header.pack_start(&reload);
    header.pack_end(&copy);

    let lower = gtk::Box::builder().spacing(20).homogeneous(true).build();
    // Con su propio desplazamiento, una lista larga no aleja el detalle de lo que se elige.
    let problems = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .propagate_natural_height(true)
        .max_content_height(440)
        .valign(Align::Start)
        .child(&ui.problems)
        .build();
    lower.append(&problems);
    lower.append(&ui.detail);
    ui.detail.set_valign(Align::Start);

    ui.pages.add_named(&adw::Spinner::new(), Some("loading"));
    ui.pages.add_named(&ui.failure, Some("failure"));
    ui.pages.add_named(&ui.content(&lower), Some("content"));
    ui.toasts.set_child(Some(&ui.pages));

    let view = adw::ToolbarView::builder().content(&ui.toasts).build();
    view.add_top_bar(&header);
    view.add_top_bar(&ui.banner);
    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title("HyprBind Doctor")
        .content(&view)
        .default_width(1200)
        .default_height(860)
        .width_request(360)
        .height_request(300)
        .build();

    // En una ventana estrecha, el detalle pasa debajo de los problemas.
    if let Ok(narrow) = adw::BreakpointCondition::parse("max-width: 800sp") {
        let breakpoint = adw::Breakpoint::new(narrow);
        breakpoint.add_setter(&lower, "orientation", Some(&Orientation::Vertical.to_value()));
        breakpoint.add_setter(&lower, "homogeneous", Some(&false.to_value()));
        window.add_breakpoint(breakpoint);
    }

    let action = |action: &gio::SimpleAction, run: fn(&Rc<Window>)| {
        let ui = ui.clone();
        action.connect_activate(move |_, _| run(&ui));
        window.add_action(action);
    };
    action(&gio::SimpleAction::new("reload", None), Window::reload);
    action(&ui.copy, |ui| ui.copy());
    ui.reload();
    window.present();
}

impl Window {
    /// Todo lo que se desplaza: el teclado, la leyenda, las otras teclas y la parte de abajo.
    fn content(&self, lower: &gtk::Box) -> gtk::ScrolledWindow {
        let lang = self.lang;
        let top = adw::WrapBox::builder().child_spacing(24).line_spacing(6).build();
        top.append(&self.heading);
        top.append(&self.count);

        let keyboard = gtk::ScrolledWindow::builder()
            .vscrollbar_policy(gtk::PolicyType::Never)
            .child(&margins(&self.keyboard, 6))
            .build();
        self.keyboard.set_width_request(760);

        let legend = adw::WrapBox::builder().child_spacing(20).line_spacing(6).build();
        for (cap, name) in [
            (Cap::Free, lang.pick("Libre", "Unused")),
            (Cap::Used, lang.pick("En uso", "In use")),
            (Cap::Warning, lang.pick("Con avisos", "With warnings")),
            (Cap::Error, lang.pick("Con errores", "With errors")),
        ] {
            let swatch = gtk::Box::builder().valign(Align::Center).css_classes(["swatch"]).build();
            paint(&swatch, cap);
            let item = gtk::Box::builder().spacing(8).build();
            item.append(&swatch);
            item.append(&label(name, &["dim-label"]));
            legend.append(&item);
        }
        legend.append(&label(
            lang.pick(
                "Pulsa SUPER, CTRL, ALT o SHIFT en el dibujo para cambiar de combinación.",
                "Press SUPER, CTRL, ALT or SHIFT in the drawing to change the combination.",
            ),
            &["dim-label"],
        ));

        let page = column(18);
        for child in [top.upcast_ref::<gtk::Widget>(), keyboard.upcast_ref(), legend.upcast_ref()] {
            page.append(child);
        }
        self.others_group.append(&label(lang.pick("Fuera del dibujo", "Not in the drawing"), &["heading"]));
        self.others_group.append(&self.others);
        page.append(&self.others_group);
        page.append(lower);
        let clamp =
            adw::Clamp::builder().maximum_size(1240).tightening_threshold(1240).child(&margins(&page, 18)).build();
        gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).child(&clamp).build()
    }

    /// Analiza la configuración en otro hilo, para que la ventana siga respondiendo.
    fn reload(self: &Rc<Self>) {
        if self.loading.replace(true) {
            return;
        }
        let (ui, lang) = (self.clone(), self.lang);
        ui.title.set_subtitle(lang.pick("Revisando…", "Checking…"));
        glib::spawn_future_local(async move {
            let work = gio::spawn_blocking(move || (analyze(None, lang), keys(&layout(), lang))).await;
            ui.loading.set(false);
            match work {
                Ok((Ok(analysis), keys)) => ui.show(analysis, keys),
                Ok((Err(error), _)) => ui.fail(&text::failure(&error, lang)),
                Err(_) => ui.fail(lang.pick("El análisis se interrumpió.", "The check was interrupted.")),
            }
        });
    }

    fn fail(&self, message: &str) {
        self.state.replace(None);
        self.copy.set_enabled(false);
        self.title.set_subtitle("");
        self.banner.set_revealed(false);
        self.failure.set_description(Some(&glib::markup_escape_text(&self.tidy(message))));
        self.pages.set_visible_child_name("failure");
    }

    fn show(self: &Rc<Self>, analysis: Analysis, keys: Vec<Key>) {
        self.title.set_subtitle(&overview(&analysis.report, &analysis.context));
        self.banner.set_revealed(analysis.report.diagnostics.iter().any(|d| d.problem.is_incomplete()));
        self.draw_keyboard(&keys);
        self.list_problems(&analysis.report.diagnostics);
        let first = analysis.report.diagnostics.iter().position(|d| d.severity() != Severity::Info);
        let mods = self.state.borrow().as_ref().map_or(64, |s| s.mods);
        self.state.replace(Some(State { analysis, keys, mods, selection: Selection::Nothing }));
        self.select(first.map_or(Selection::Nothing, Selection::Problem));
        self.copy.set_enabled(true);
        self.pages.set_visible_child_name("content");
    }

    fn draw_keyboard(self: &Rc<Self>, keys: &[Key]) {
        clear(&self.keyboard, |list, child| list.remove(child));
        let mut caps = Vec::new();
        for (index, key) in keys.iter().enumerate() {
            let times = gtk::Label::builder()
                .halign(Align::End)
                .valign(Align::Start)
                .css_classes(["times"])
                .visible(false)
                .build();
            let overlay = gtk::Overlay::builder().child(&gtk::Label::new(Some(&key.label))).build();
            overlay.add_overlay(&times);
            let height = if key.row == 0 { 42 } else { 50 };
            let button = gtk::ToggleButton::builder()
                .child(&overlay)
                .css_classes(["key"])
                .height_request(height)
                .margin_start(3)
                .margin_end(3)
                .build();
            if key.label.chars().count() > 2 {
                button.add_css_class("small");
            }
            let ui = self.clone();
            match key.modifier {
                Some(mask) => {
                    button.add_css_class("modifier");
                    button.connect_clicked(move |_| ui.toggle(mask));
                }
                None => {
                    button.connect_clicked(move |_| ui.select(Selection::Key(index)));
                }
            }
            self.keyboard.attach(&button, key.column, key.row, key.width, key.height);
            caps.push((button, times));
        }
        debug_assert!(keys.iter().all(|k| k.column + k.width <= COLUMNS));
        self.caps.replace(caps);
    }

    fn toggle(self: &Rc<Self>, mask: u32) {
        if let Some(state) = self.state.borrow_mut().as_mut() {
            state.mods ^= mask;
            state.selection = Selection::Nothing;
        }
        self.refresh();
    }

    /// Elige algo y, si es un problema, cambia a sus modificadores.
    fn select(self: &Rc<Self>, selection: Selection) {
        if let Some(state) = self.state.borrow_mut().as_mut() {
            if let Selection::Problem(index) = selection
                && let Some((mods, _)) = locate(&state.keys, &state.analysis.report.diagnostics[index])
            {
                state.mods = mods;
            }
            state.selection = selection;
        }
        self.refresh();
    }

    /// Pinta el teclado y el detalle según lo elegido.
    fn refresh(self: &Rc<Self>) {
        let state = self.state.borrow();
        let Some(state) = state.as_ref() else { return };
        let lang = self.lang;
        let report = &state.analysis.report;
        let board = board(report, &state.keys, state.mods);
        let marked = match state.selection {
            Selection::Key(index) => Some(index),
            Selection::Problem(index) => locate(&state.keys, &report.diagnostics[index]).and_then(|(_, key)| key),
            _ => None,
        };

        let (mut used, mut free) = (0, 0);
        for (index, (button, times)) in self.caps.borrow().iter().enumerate() {
            let key = &state.keys[index];
            if let Some(mask) = key.modifier {
                button.set_active(state.mods & mask != 0);
                continue;
            }
            let slot = &board.slots[index];
            let cap = slot.cap();
            if cap == Cap::Free {
                free += 1
            } else {
                used += 1
            }
            paint(button, cap);
            button.set_active(marked == Some(index));
            times.set_visible(slot.times().is_some());
            times.set_label(&slot.times().unwrap_or_default().to_string());
            let spoken = format!("{}, {}", key.combo(state.mods), cap_name(cap, lang));
            button.update_property(&[accessible::Property::Label(&spoken)]);
        }

        let mods = held(state.mods);
        self.heading.set_label(&match mods.as_str() {
            "" => lang.pick("Teclas sin modificadores", "Keys without modifiers").to_owned(),
            mods => lang.pick(format!("Teclas con {mods}"), format!("Keys with {mods}")),
        });
        self.count
            .set_label(&lang.pick(format!("{used} en uso y {free} libres"), format!("{used} in use, {free} unused")));

        self.list_others(&board, &state.selection);

        clear(&self.detail, |list, child| list.remove(child));
        match &state.selection {
            Selection::Nothing => {
                self.detail.append(&label(lang.pick("Elige una tecla", "Choose a key"), &["title-3"]));
                self.detail.append(&label(
                    lang.pick(
                        "Pulsa una tecla del dibujo para ver qué hace y en qué archivo está.",
                        "Press a key in the drawing to see what it does and which file it is in.",
                    ),
                    &[],
                ));
            }
            Selection::Key(index) => self.slot(&state.keys[*index].combo(state.mods), "", &board.slots[*index]),
            Selection::Other(key, submap) => {
                let combo = if mods.is_empty() { key.clone() } else { format!("{mods} + {key}") };
                let slot = board.others.iter().find(|(k, s, _)| k == key && s == submap);
                self.slot(&combo, submap, slot.map_or(&Slot::default(), |(_, _, slot)| slot));
            }
            Selection::Problem(index) => {
                let diagnostic = &report.diagnostics[*index];
                self.detail_title(&diagnostic.combo, &diagnostic.submap);
                self.diagnostic(diagnostic);
            }
        }
    }

    /// Las teclas que no están en el dibujo. Solo cambia los botones si cambia la lista,
    /// para no quitarle el foco al que se acaba de pulsar.
    fn list_others(self: &Rc<Self>, board: &Board, selection: &Selection) {
        let mut shown = self.shown_others.borrow_mut();
        let own = |(key, submap, _): &(String, &str, Slot)| Selection::Other(key.clone(), (*submap).to_owned());
        if !shown.iter().map(|(other, _)| other).eq(board.others.iter().map(own).collect::<Vec<_>>().iter()) {
            clear(&self.others, |list, child| list.remove(child));
            shown.clear();
            for other @ (key, submap, _) in &board.others {
                let name = if submap.is_empty() { key.clone() } else { format!("{key} ({submap})") };
                let button = gtk::ToggleButton::with_label(&self.tidy(&name));
                button.set_css_classes(&["key", "other"]);
                let (ui, own) = (self.clone(), own(other));
                button.connect_clicked({
                    let own = own.clone();
                    move |_| ui.select(own.clone())
                });
                self.others.append(&button);
                shown.push((own, button));
            }
        }
        self.others_group.set_visible(!shown.is_empty());
        for ((own, button), (_, _, slot)) in shown.iter().zip(&board.others) {
            paint(button, slot.cap());
            button.set_active(selection == own);
        }
    }

    fn list_problems(self: &Rc<Self>, diagnostics: &[Diagnostic]) {
        let lang = self.lang;
        clear(&self.problems, |list, child| list.remove(child));
        let count = |severity| diagnostics.iter().filter(|d| d.severity() == severity).count();
        let title = match (count(Severity::Error), count(Severity::Warning)) {
            (0, 0) => lang.pick("Sin errores ni avisos", "No errors or warnings").to_owned(),
            (errors, warnings) => {
                let plural = |n, one, many| match n {
                    0 => None,
                    1 => Some(format!("1 {one}")),
                    n => Some(format!("{n} {many}")),
                };
                let errors = plural(errors, "error", lang.pick("errores", "errors"));
                let warnings = plural(warnings, lang.pick("aviso", "warning"), lang.pick("avisos", "warnings"));
                let found: Vec<_> = errors.into_iter().chain(warnings).collect();
                found.join(lang.pick(" y ", " and "))
            }
        };
        self.problems.append(&label(&title, &["title-4"]));

        let list =
            || gtk::ListBox::builder().selection_mode(gtk::SelectionMode::None).css_classes(["boxed-list"]).build();
        let (problems, notes) = (list(), list());
        let group = adw::ExpanderRow::builder()
            .title(format!("{} ({})", lang.pick("Notas", "Notes"), count(Severity::Info)))
            .build();
        notes.append(&group);
        for (index, diagnostic) in diagnostics.iter().enumerate() {
            let message = capitalized(&text::message(diagnostic, lang));
            let (title, subtitle) = match diagnostic.combo.as_str() {
                "" => (message, String::new()),
                combo => (combo.to_owned(), message),
            };
            let row = adw::ActionRow::builder().use_markup(false).activatable(true).build();
            row.set_title(&self.tidy(&title));
            row.set_subtitle(&self.tidy(&subtitle));
            let ui = self.clone();
            row.connect_activated(move |_| ui.select(Selection::Problem(index)));
            if diagnostic.severity() == Severity::Info {
                group.add_row(&row);
                continue;
            }
            let (tag, cap) = match diagnostic.severity() {
                Severity::Error => ("Error", Cap::Error),
                _ => (lang.pick("Aviso", "Warning"), Cap::Warning),
            };
            let tag =
                gtk::Label::builder().label(tag).width_request(64).valign(Align::Center).css_classes(["tag"]).build();
            paint(&tag, cap);
            row.add_prefix(&tag);
            problems.append(&row);
        }
        problems.set_visible(problems.first_child().is_some());
        notes.set_visible(count(Severity::Info) > 0);
        self.problems.append(&problems);
        self.problems.append(&notes);
    }

    fn detail_title(&self, combo: &str, submap: &str) {
        let lang = self.lang;
        if !combo.is_empty() {
            self.detail.append(&label(&self.tidy(combo), &["title-3"]));
        }
        if !submap.is_empty() {
            let text = format!("{}: {submap}", lang.pick("Submapa", "Submap"));
            self.detail.append(&label(&self.tidy(&text), &["dim-label"]));
        }
    }

    /// Todo lo que se sabe de una combinación.
    fn slot(&self, combo: &str, submap: &str, slot: &Slot) {
        let lang = self.lang;
        self.detail_title(combo, submap);
        if slot.cap() == Cap::Free {
            self.detail.append(&label(
                lang.pick(
                    "Está libre: ningún atajo de Hyprland la usa. Algunas aplicaciones podrían usarla por su cuenta.",
                    "It is unused: no Hyprland bind uses it. Some applications could use it on their own.",
                ),
                &[],
            ));
        }
        for diagnostic in &slot.diagnostics {
            self.diagnostic(diagnostic);
        }
        // Los que ya salen con su problema no se repiten.
        let shown = |bind: &Bind| slot.diagnostics.iter().flat_map(|d| &d.origins).any(|o| o.at == bind.at);
        for bind in slot.binds.iter().filter(|bind| !shown(bind)) {
            if !bind.desc.is_empty() {
                self.detail.append(&label(&self.tidy(&bind.desc), &[]));
            }
            self.origin(&bind.at, Some(&bind.action), &bind.flags);
        }
        if slot.binds.len() > 1 && slot.times().is_none() {
            self.detail.append(&label(text::harmless_repetition(lang), &[]));
        }
    }

    fn diagnostic(&self, diagnostic: &Diagnostic) {
        let message = capitalized(&text::message(diagnostic, self.lang));
        self.detail.append(&label(&self.tidy(&message), &[]));
        for origin in &diagnostic.origins {
            self.origin(&origin.at, origin.action.as_ref(), &[]);
        }
        if let Some(suggestion) = text::suggestion(diagnostic, self.lang) {
            self.detail.append(&label(&self.tidy(&suggestion), &["heading"]));
        }
    }

    /// La línea implicada, lo que hace, sus condiciones y quién la cargó.
    fn origin(&self, at: &[Loc], action: Option<&Action>, flags: &[String]) {
        let Some((first, rest)) = at.split_first() else { return };
        let lang = self.lang;
        let place = |loc: &Loc| format!("{}:{}", loc.file, loc.line);
        let row = column(2);
        row.add_css_class("origin");
        row.append(&label(&self.tidy(&place(first)), &["heading"]));
        if let Some(action) = action {
            row.append(&label(&self.tidy(&text::action(action, lang)), &["monospace"]));
        }
        if !flags.is_empty() {
            row.append(&label(&self.tidy(&flags.join(", ")), &["dim-label"]));
        }
        if !rest.is_empty() {
            let chain: Vec<_> = rest.iter().map(place).collect();
            let text = format!("{} {}", lang.pick("Cargado desde", "Loaded from"), chain.join(" ← "));
            row.append(&label(&self.tidy(&text), &["dim-label", "caption"]));
        }
        self.detail.append(&row);
    }

    fn copy(&self) {
        let lang = self.lang;
        let state = self.state.borrow();
        let Some(state) = state.as_ref() else { return };
        let (report, context) = forum_report(state.analysis.report.clone(), state.analysis.context.clone());
        self.toasts.clipboard().set_text(&(VERSION.to_owned() + &output::text(&report, &View::Check, &context)));
        self.toasts.add_toast(adw::Toast::new(
            lang.pick(
                "Informe copiado. Repásalo antes de publicarlo.",
                "Report copied. Read it before you publish it.",
            ),
        ));
    }

    /// Lo que viene de la configuración, sin caracteres engañosos y con `~`.
    fn tidy(&self, text: &str) -> String {
        tidy(text, &std::env::var("HOME").unwrap_or_default())
    }
}

fn cap_name(cap: Cap, lang: Lang) -> &'static str {
    match cap {
        Cap::Free => lang.pick("libre", "unused"),
        Cap::Used => lang.pick("en uso", "in use"),
        Cap::Warning => lang.pick("con avisos", "with warnings"),
        Cap::Error => lang.pick("con errores", "with errors"),
    }
}

/// Le pone a un elemento el color de una tecla.
fn paint(widget: &impl IsA<gtk::Widget>, cap: Cap) {
    for (class, own) in [("used", Cap::Used), ("warning-fill", Cap::Warning), ("error-fill", Cap::Error)] {
        if cap == own { widget.add_css_class(class) } else { widget.remove_css_class(class) }
    }
}

fn label(text: &str, classes: &[&str]) -> gtk::Label {
    gtk::Label::builder()
        .label(text)
        .css_classes(classes.to_vec())
        .xalign(0.0)
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .build()
}

fn column(spacing: i32) -> gtk::Box {
    gtk::Box::builder().orientation(Orientation::Vertical).spacing(spacing).build()
}

fn margins<W: IsA<gtk::Widget>>(widget: &W, size: i32) -> W {
    widget.set_margin_top(size);
    widget.set_margin_bottom(size);
    widget.set_margin_start(size);
    widget.set_margin_end(size);
    widget.clone()
}

fn clear<W: IsA<gtk::Widget>>(widget: &W, remove: fn(&W, &gtk::Widget)) {
    while let Some(child) = widget.first_child() {
        remove(widget, &child);
    }
}

/// Con mayúscula inicial, porque en la ventana no va detrás de la combinación.
fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| first.to_uppercase().collect::<String>() + chars.as_str())
}
