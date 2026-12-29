//! samo's window: how to dictate and what was dictated, the user's words, and the settings.

use std::cell::RefCell;
use std::rc::Rc;

use gtk4 as gtk;
use gtk4::prelude::*;
use gtk4::{gio, glib};
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::keys::Key;
use crate::models;
use crate::store::{Dictation, Replacement, Settings, autostart, now};
use crate::{Msg, Outbox};

/// More would make the window slow to open. They are all still in the file.
const SHOWN: usize = 200;

const SHARING: &str = "This shows us where people get stuck, and when samo fails or freezes. It never has what you say or write. <a href=\"https://github.com/olllayor/samo/blob/main/docs/privacy.md#usage-statistics\">What is shared</a>";

/// What the window has to say about samo's parts.
#[derive(Default)]
pub struct State {
    pub engine_ready: bool,
    pub keys_ready: bool,
    pub key_problem: Option<String>,
    pub model_problem: Option<String>,
    /// 0 to 1 while downloading.
    pub progress: Option<f64>,
}

impl State {
    pub fn line(&self, settings: &Settings) -> String {
        if self.progress.is_some() {
            return "Downloading the language model…".into();
        }
        if let Some(p) = &self.model_problem {
            return p.clone();
        }
        if !self.engine_ready {
            return "Loading…".into();
        }
        format!("Hold {} and speak", settings.key.name())
    }
}

type Rows = Rc<RefCell<Vec<gtk::Widget>>>;

pub struct Ui {
    pub window: adw::ApplicationWindow,
    out: Outbox,
    key: gtk::Label,
    stats: gtk::Label,
    offer: adw::ActionRow,
    sharing_notice: adw::ActionRow,
    count: adw::SwitchRow,
    status: adw::ActionRow,
    status_group: adw::PreferencesGroup,
    again: gtk::Button,
    progress: gtk::ProgressBar,
    history: gtk::ListBox,
    history_pages: gtk::Stack,
    languages: adw::PreferencesGroup,
    language_rows: Rows,
    words: adw::PreferencesGroup,
    word_rows: Rows,
    replacements: adw::PreferencesGroup,
    replacement_rows: Rows,
    delete_all: adw::ActionRow,
    /// What the lists show, so that they are only built again when it changes.
    shown: RefCell<Option<Settings>>,
}

impl Ui {
    pub fn new(app: &adw::Application, settings: &Settings, out: Outbox) -> Ui {
        let pages = adw::ViewStack::new();

        // Home
        let key = gtk::Label::builder().css_classes(["samo-key"]).build();
        let title = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        title.append(&gtk::Label::builder().label("Hold").css_classes(["title-2"]).build());
        title.append(&key);
        title.append(&gtk::Label::builder().label("and speak").css_classes(["title-2"]).build());
        let hint = gtk::Label::builder()
            .label("Tap it twice to keep listening without holding. Esc cancels. samo keeps running when you close this window.")
            .css_classes(["dim-label"])
            .xalign(0.0)
            .wrap(true)
            .build();
        let stats = gtk::Label::builder().css_classes(["dim-label", "numeric"]).xalign(0.0).visible(false).build();

        let status = adw::ActionRow::builder().title_lines(0).subtitle_lines(0).build();
        let again = gtk::Button::builder().label("Try again").valign(gtk::Align::Center).build();
        let progress = gtk::ProgressBar::builder().valign(gtk::Align::Center).width_request(160).build();
        status.add_suffix(&progress);
        status.add_suffix(&again);
        let o = out.clone();
        again.connect_clicked(move |_| o.send(Msg::TryAgain));
        let offer = adw::ActionRow::new();
        let add = gtk::Button::builder().label("Add").valign(gtk::Align::Center).css_classes(["suggested-action"]).build();
        let no = gtk::Button::builder().label("No").valign(gtk::Align::Center).build();
        offer.add_suffix(&no);
        offer.add_suffix(&add);
        edit_on_click(&no, &out, |s| s.language_offer = None);
        edit_on_click(&add, &out, |s| {
            if let Some(code) = s.language_offer.clone() {
                s.add_language(&code);
            }
        });
        let status_group = adw::PreferencesGroup::new();
        status_group.add(&status);
        status_group.add(&offer);
        let sharing_notice = adw::ActionRow::builder()
            .title("samo shares how it is used")
            .subtitle(SHARING)
            .subtitle_lines(0)
            .title_lines(0)
            .build();
        let off = gtk::Button::builder().label("Turn off").valign(gtk::Align::Center).build();
        let ok = gtk::Button::builder().label("OK").valign(gtk::Align::Center).build();
        sharing_notice.add_suffix(&off);
        sharing_notice.add_suffix(&ok);
        edit_on_click(&off, &out, |s| s.share_use = Some(false));
        edit_on_click(&ok, &out, |s| s.knows_sharing = true);
        // nothing is shared before this was on the screen
        let o = out.clone();
        sharing_notice.connect_map(move |_| {
            o.send(Msg::Edit(Box::new(|s| {
                s.share_use.get_or_insert(true);
            })));
        });
        status_group.add(&sharing_notice);

        let history = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .css_classes(["boxed-list"])
            .valign(gtk::Align::Start)
            .build();
        let empty = gtk::Label::builder()
            .label("Click into any text field, hold the key and say something.\nWhat you dictate is listed here.")
            .css_classes(["dim-label"])
            .justify(gtk::Justification::Center)
            .margin_top(48)
            .build();
        let history_pages = gtk::Stack::builder().vhomogeneous(false).build();
        history_pages.add_named(&empty, Some("empty"));
        history_pages.add_named(&history, Some("list"));

        let home = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(12)
            .margin_top(24)
            .margin_bottom(24)
            .margin_start(12)
            .margin_end(12)
            .build();
        home.append(&title);
        home.append(&hint);
        home.append(&stats);
        home.append(&status_group);
        home.append(&history_pages);
        let clamp = adw::Clamp::builder().maximum_size(640).child(&home).build();
        let scroll = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).child(&clamp).build();
        pages.add_titled_with_icon(&scroll, Some("home"), "Home", "audio-input-microphone-symbolic");

        // Words
        let words_page = adw::PreferencesPage::new();
        let words = adw::PreferencesGroup::builder()
            .title("Names and terms")
            .description("samo listens for these and spells them your way.")
            .build();
        let new_word = adw::EntryRow::builder().title("Add a word").show_apply_button(true).build();
        let o = out.clone();
        new_word.connect_apply(move |row| {
            let word = row.text().trim().to_string();
            row.set_text("");
            if !word.is_empty() {
                o.send(Msg::Edit(Box::new(move |s| {
                    s.vocabulary.retain(|w| *w != word);
                    s.vocabulary.insert(0, word);
                })));
            }
        });
        words.add(&new_word);
        let replacements = adw::PreferencesGroup::builder()
            .title("Replacements")
            .description("When samo hears the first, it writes the second. Good for words it keeps getting wrong, and for shortcuts such as “my address”.")
            .build();
        let from = adw::EntryRow::builder().title("When I say").build();
        let to = adw::EntryRow::builder().title("Write").show_apply_button(true).build();
        let (o, f) = (out.clone(), from.clone());
        to.connect_apply(move |to| {
            let new = Replacement { from: f.text().trim().into(), to: to.text().trim().into() };
            if new.from.is_empty() {
                f.grab_focus();
                return;
            }
            f.set_text("");
            to.set_text("");
            o.send(Msg::Edit(Box::new(move |s| {
                s.replacements.retain(|r| r.from.to_lowercase() != new.from.to_lowercase());
                s.replacements.insert(0, new);
            })));
        });
        replacements.add(&from);
        replacements.add(&to);
        words_page.add(&words);
        words_page.add(&replacements);
        pages.add_titled_with_icon(&words_page, Some("words"), "Words", "accessories-dictionary-symbolic");

        // Settings
        let page = adw::PreferencesPage::new();
        let dictation = adw::PreferencesGroup::builder().title("Dictation").build();
        let names = Key::ALL.map(Key::name);
        let key_row = adw::ComboRow::builder()
            .title("Key")
            .subtitle("Other apps see it too, so pick one that does nothing on its own")
            .model(&gtk::StringList::new(&names))
            .selected(Key::ALL.iter().position(|k| *k == settings.key).unwrap_or(0) as u32)
            .build();
        let o = out.clone();
        key_row.connect_selected_notify(move |row| {
            if let Some(&key) = Key::ALL.get(row.selected() as usize) {
                o.send(Msg::Edit(Box::new(move |s| s.key = key)));
            }
        });
        dictation.add(&key_row);
        dictation.add(&switch("Sounds when listening starts and stops", "", settings.sounds, &out, |s, on| s.sounds = on));
        let login = adw::SwitchRow::builder().title("Start samo at login").active(autostart::is_on()).build();
        login.connect_active_notify(|row| {
            if let Err(e) = autostart::set(row.is_active()) {
                row.set_subtitle(&format!("This did not work: {e}"));
            }
        });
        dictation.add(&login);

        let languages = adw::PreferencesGroup::builder()
            .title("Languages")
            .description("With several, samo hears which one you speak, once for each dictation. Fewer is more reliable.")
            .build();
        let add = gtk::Button::builder()
            .child(&adw::ButtonContent::builder().icon_name("list-add-symbolic").label("Add").build())
            .css_classes(["flat"])
            .valign(gtk::Align::Center)
            .build();
        languages.set_header_suffix(Some(&add));
        let o = out.clone();
        add.connect_clicked(move |button| choose_language(button, &o));

        let bar = adw::PreferencesGroup::builder().title("Bar").build();
        bar.add(&switch("Show the text while speaking", "", settings.preview, &out, |s, on| s.preview = on));
        bar.add(&switch("At the top of the screen", "", settings.bar_on_top, &out, |s, on| s.bar_on_top = on));

        let writing = adw::PreferencesGroup::builder().title("Writing").description("Both are for English.").build();
        writing.add(&switch("Leave out “um” and doubled words", "", settings.remove_fillers, &out, |s, on| {
            s.remove_fillers = on;
        }));
        writing.add(&switch(
            "Spoken commands",
            "“New line”, “new paragraph” and “scratch that”",
            settings.spoken_commands,
            &out,
            |s, on| s.spoken_commands = on,
        ));

        let past = adw::PreferencesGroup::builder()
            .title("History")
            .description("Only the text, in a file on this computer that only you can read. Your voice is never saved.")
            .build();
        const DAYS: [(u32, &str); 4] = [(0, "Not at all"), (1, "For 1 day"), (30, "For 30 days"), (365, "For a year")];
        let keep = adw::ComboRow::builder()
            .title("Keep dictations")
            .model(&gtk::StringList::new(&DAYS.map(|(_, name)| name)))
            .selected(DAYS.iter().position(|(d, _)| *d == settings.history_days).unwrap_or(2) as u32)
            .build();
        let o = out.clone();
        keep.connect_selected_notify(move |row| {
            if let Some(&(days, _)) = DAYS.get(row.selected() as usize) {
                o.send(Msg::Edit(Box::new(move |s| s.history_days = days)));
            }
        });
        past.add(&keep);
        let delete_all = adw::ActionRow::new();
        let delete = gtk::Button::builder()
            .label("Delete all…")
            .valign(gtk::Align::Center)
            .css_classes(["destructive-action"])
            .build();
        let o = out.clone();
        delete.connect_clicked(move |button| ask_to_delete(button, &o));
        delete_all.add_suffix(&delete);
        past.add(&delete_all);

        page.add(&dictation);
        page.add(&languages);
        page.add(&bar);
        page.add(&writing);
        page.add(&past);
        let usage = adw::PreferencesGroup::builder()
            .title("Usage")
            .description(SHARING)
            .visible(samo_core::usage::url().is_some())
            .build();
        let count = switch("Share how samo is used", "", settings.share_use == Some(true), &out, |s, on| s.share_use = Some(on));
        usage.add(&count);
        page.add(&usage);
        pages.add_titled_with_icon(&page, Some("settings"), "Settings", "emblem-system-symbolic");

        // the frame around the pages
        let switcher = adw::ViewSwitcher::builder().stack(&pages).policy(adw::ViewSwitcherPolicy::Wide).build();
        let menu = gio::Menu::new();
        menu.append(Some("Quit samo"), Some("app.quit"));
        let header = adw::HeaderBar::builder().title_widget(&switcher).build();
        header.pack_end(&gtk::MenuButton::builder().icon_name("open-menu-symbolic").tooltip_text("Menu").menu_model(&menu).build());
        let view = adw::ToolbarView::builder().content(&pages).build();
        view.add_top_bar(&header);
        let window = adw::ApplicationWindow::builder()
            .application(app)
            .title("samo")
            .icon_name(crate::APP_ID)
            .default_width(720)
            .default_height(640)
            .hide_on_close(true)
            .content(&view)
            .build();

        let css = gtk::CssProvider::new();
        css.load_from_string(
            ".samo-key { font-weight: 700; font-size: 1.15em; padding: 3px 12px; border-radius: 8px;
             background: alpha(currentColor, 0.08); border: 1px solid alpha(currentColor, 0.2); }",
        );
        gtk::style_context_add_provider_for_display(
            &gtk::prelude::WidgetExt::display(&window),
            &css,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );

        Ui {
            window,
            out,
            key,
            stats,
            offer,
            sharing_notice,
            count,
            status,
            status_group,
            again,
            progress,
            history,
            history_pages,
            languages,
            language_rows: Rows::default(),
            words,
            word_rows: Rows::default(),
            replacements,
            replacement_rows: Rows::default(),
            delete_all,
            shown: RefCell::default(),
        }
    }

    pub fn show(&self, state: &State, settings: &Settings) {
        self.key.set_label(settings.key.name());

        let (mut title, mut subtitle, mut again) = (String::new(), String::new(), false);
        if let Some(why) = &state.key_problem {
            title = "samo can't see its key".into();
            subtitle = format!("{why}. Install samo from its .deb package, which sets this up.");
            again = true;
        } else if state.progress.is_some() {
            title = "Downloading the language model".into();
            subtitle = "Only once. After that samo works without the internet.".into();
        } else if let Some(problem) = &state.model_problem {
            title.clone_from(problem);
            again = true;
        }
        self.status.set_title(&glib::markup_escape_text(&title));
        self.status.set_subtitle(&glib::markup_escape_text(&subtitle));
        self.status.set_visible(!title.is_empty());
        self.again.set_visible(again);
        self.progress.set_visible(state.progress.is_some() && !again);
        self.progress.set_fraction(state.progress.unwrap_or_default());
        if let Some(code) = &settings.language_offer {
            self.offer.set_title(&glib::markup_escape_text(&format!("You also speak {}. Add it?", models::name(code))));
        }
        self.offer.set_visible(settings.language_offer.is_some());
        let notice = !settings.knows_sharing && settings.share_use != Some(false) && samo_core::usage::url().is_some();
        self.sharing_notice.set_visible(notice);
        if let Some(on) = settings.share_use {
            self.count.set_active(on); // it may have been turned off on the home page
        }
        self.status_group.set_visible(!title.is_empty() || settings.language_offer.is_some() || notice);

        let old = self.shown.replace(Some(settings.clone()));
        if old.as_ref().is_none_or(|o| o.languages != settings.languages) {
            let several = settings.languages.len() > 1;
            let rows = settings.languages.iter().map(|code| {
                let gone = code.clone();
                let row = adw::ActionRow::builder().title(models::name(code)).build();
                if several {
                    row.add_suffix(&self.remove(move |s| s.languages.retain(|l| *l != gone)));
                }
                row
            });
            fill(&self.languages, &self.language_rows, rows);
        }
        if old.as_ref().is_none_or(|o| o.vocabulary != settings.vocabulary) {
            let rows = settings.vocabulary.iter().map(|word| {
                let gone = word.clone();
                let row = adw::ActionRow::builder().title(glib::markup_escape_text(word)).build();
                row.add_suffix(&self.remove(move |s| s.vocabulary.retain(|w| *w != gone)));
                row
            });
            fill(&self.words, &self.word_rows, rows);
        }
        if old.as_ref().is_none_or(|o| o.replacements != settings.replacements) {
            let rows = settings.replacements.iter().map(|r| {
                let gone = r.clone();
                let title = glib::markup_escape_text(&format!("{} → {}", r.from, r.to));
                let row = adw::ActionRow::builder().title(title).build();
                row.add_suffix(&self.remove(move |s| s.replacements.retain(|x| *x != gone)));
                row
            });
            fill(&self.replacements, &self.replacement_rows, rows);
        }
    }

    fn remove(&self, edit: impl Fn(&mut Settings) + Clone + Send + 'static) -> gtk::Button {
        let button = icon_button("user-trash-symbolic", "Remove");
        edit_on_click(&button, &self.out, edit);
        button
    }

    pub fn show_history(&self, items: &[Dictation]) {
        self.history.remove_all();
        for d in items.iter().take(SHOWN) {
            let row = adw::ActionRow::builder()
                .title(glib::markup_escape_text(&d.text))
                .subtitle(when(d.time))
                .title_lines(0)
                .build();
            let copy = icon_button("edit-copy-symbolic", "Copy");
            let (o, text) = (self.out.clone(), d.text.clone());
            copy.connect_clicked(move |_| o.send(Msg::Copy(text.clone())));
            let forget = icon_button("user-trash-symbolic", "Delete");
            let (o, gone) = (self.out.clone(), d.clone());
            forget.connect_clicked(move |_| o.send(Msg::Forget(gone.clone())));
            row.add_suffix(&copy);
            row.add_suffix(&forget);
            self.history.append(&row);
        }
        self.history_pages.set_visible_child_name(if items.is_empty() { "empty" } else { "list" });
        self.stats.set_label(&numbers(items));
        self.stats.set_visible(!items.is_empty());
        self.delete_all.set_title(&format!("{} kept", items.len()));
        self.delete_all.set_sensitive(!items.is_empty());
    }
}

fn numbers(items: &[Dictation]) -> String {
    let words = |d: &Dictation| d.text.split_whitespace().count();
    let all: usize = items.iter().map(words).sum();
    let mut line = if all == 1 { "1 word".to_string() } else { format!("{all} words") };
    let long: Vec<_> = items.iter().filter(|d| d.seconds >= 3.0).collect();
    let minutes = long.iter().map(|d| d.seconds).sum::<f32>() / 60.0;
    if minutes > 0.0 {
        let said: usize = long.iter().map(|d| words(d)).sum();
        line += &format!("  ·  {:.0} words a minute", said as f32 / minutes);
    }
    // the middle one, so that a single slow one does not hide the rest
    let mut waits: Vec<f32> = items.iter().take(50).map(|d| d.wait).collect();
    waits.sort_by(f32::total_cmp);
    if let Some(wait) = waits.get(waits.len() / 2) {
        line += &format!("  ·  text ready {wait:.2} s after letting go");
    }
    line
}

fn when(time: i64) -> String {
    let local = |t| glib::DateTime::from_unix_local(t).ok();
    let (Some(then), Some(today)) = (local(time), local(now())) else { return String::new() };
    let same_day = then.ymd() == today.ymd();
    then.format(if same_day { "%X" } else { "%x, %X" }).map(Into::into).unwrap_or_default()
}

fn icon_button(icon: &str, name: &str) -> gtk::Button {
    gtk::Button::builder().icon_name(icon).tooltip_text(name).valign(gtk::Align::Center).css_classes(["flat"]).build()
}

fn edit_on_click(button: &gtk::Button, out: &Outbox, edit: impl Fn(&mut Settings) + Clone + Send + 'static) {
    let out = out.clone();
    button.connect_clicked(move |_| out.send(Msg::Edit(Box::new(edit.clone()))));
}

fn switch(title: &str, subtitle: &str, on: bool, out: &Outbox, set: fn(&mut Settings, bool)) -> adw::SwitchRow {
    let row = adw::SwitchRow::builder().title(title).subtitle(subtitle).active(on).build();
    let out = out.clone();
    row.connect_active_notify(move |row| {
        let on = row.is_active();
        out.send(Msg::Edit(Box::new(move |s| set(s, on))));
    });
    row
}

/// Replaces the rows at the end of a group.
fn fill(group: &adw::PreferencesGroup, old: &Rows, rows: impl Iterator<Item = adw::ActionRow>) {
    let mut old = old.borrow_mut();
    for row in old.drain(..) {
        group.remove(&row);
    }
    for row in rows {
        group.add(&row);
        old.push(row.upcast());
    }
}

fn choose_language(button: &gtk::Button, out: &Outbox) {
    let search = gtk::SearchEntry::builder().placeholder_text("Search").build();
    let list = gtk::ListBox::builder().css_classes(["boxed-list"]).valign(gtk::Align::Start).build();
    let dialog = adw::Dialog::builder().title("Add a language").content_width(360).content_height(480).build();
    for (code, name) in models::languages() {
        let row = adw::ActionRow::builder().title(name).activatable(true).build();
        let (out, dialog) = (out.clone(), dialog.clone());
        row.connect_activated(move |_| {
            out.send(Msg::Edit(Box::new(move |s| s.add_language(code))));
            dialog.close();
        });
        list.append(&row);
    }
    let wanted = search.clone();
    list.set_filter_func(move |row| {
        let title = row.downcast_ref::<adw::ActionRow>().map(|r| r.title().to_lowercase()).unwrap_or_default();
        title.contains(&wanted.text().trim().to_lowercase())
    });
    let filtered = list.clone();
    search.connect_search_changed(move |_| filtered.invalidate_filter());
    let content = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(12)
        .margin_top(6)
        .margin_bottom(18)
        .margin_start(18)
        .margin_end(18)
        .build();
    content.append(&search);
    content.append(&list);
    let scroll = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).child(&content).build();
    let view = adw::ToolbarView::builder().content(&scroll).build();
    view.add_top_bar(&adw::HeaderBar::new());
    dialog.set_child(Some(&view));
    dialog.set_focus(Some(&search));
    dialog.present(Some(button));
}

fn ask_to_delete(button: &gtk::Button, out: &Outbox) {
    let question = adw::AlertDialog::new(Some("Delete all dictations?"), Some("This can't be undone."));
    question.add_responses(&[("cancel", "Cancel"), ("delete", "Delete")]);
    question.set_response_appearance("delete", adw::ResponseAppearance::Destructive);
    let out = out.clone();
    question.connect_response(Some("delete"), move |_, _| out.send(Msg::ForgetAll));
    question.present(Some(button));
}
