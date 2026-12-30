use crate::brand;
use crate::config::{AppConfig, AppThemeMode};
use crate::edge_scrollbar::{EDITOR_BOTTOM_FADE_HEIGHT, EdgeScrollbar};
use crate::editor_tab::{TabDocument, lowest_unused_untitled_index};
use crate::fs_util::atomic_write;
use crate::ipc::{IpcMessage, IpcServer};
use crate::markdown::{MarkdownStyleResolver, markdown_highlighter_factory, url_at_position};
use crate::session::{SessionManifest, SessionStore, SessionTab};
use crate::setting_slider::SettingSlider;
use crate::shortcuts::{ShortcutAction, apply_keybindings, validate_keystroke_string};
use crate::themes::{
    ACCENT_SWATCHES, CustomTheme, THEME_PRESETS, apply_resolved_theme, hex_color, parse_hex_rgb,
    resolve_palette,
};
use crate::vault::{
    MAX_SYNC_EXPAND_ENTRIES, SidebarTreeRow, VaultEntry, VaultWatcher, display_entry_name,
    existing_untitled_indices_in_dir, existing_untitled_indices_in_entries,
    expand_dir_sync_bounded, inline_create_slot, insert_entry_sorted, move_entry, rename_entry,
    rename_stem_selection_len, resolve_implicit_save_dir, resolve_new_file_name,
    retarget_entries_after_rename, scan_vault_tree, search_vault_entries,
    should_refresh_vault_on_open, sidebar_row_at, unique_target_path, validate_entry_name,
};
use crate::window_controls::{
    EdgeWindowControls, TitleBarControlsMode, titlebar_controls_mode,
};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::animation::{ease_in_out_cubic, ease_out_cubic};
use gpui_kit::base::input::{DiagnosticColors, Editor as BaseEditor, InputEditorStyle};
use gpui_kit::base::{
    ReduceMotionPreference, ScrollbarAxis, ScrollbarHandle as _, Selectable as _,
    set_reduce_motion_preference,
};
use crate::color_picker::{
    ColorFieldId, format_hex_rgb, hsl_to_rgb, render_color_picker_trigger, rgb_to_hsl,
};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::dialog::{DialogEntrance, DialogFooter};
use gpui_kit::component::input::{
    EditorState, Escape, GutterStyle, Input, InputEvent, InputState, default_context_menu,
};
use gpui_kit::component::label::Label;
use gpui_kit::component::menu::{ContextMenuExt as _, PopupMenuItem};
use gpui_kit::component::native_menu::NativeMenu;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::slider::{SliderEvent, SliderState, SliderValue};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{
    ActiveTheme as _, Icon, IconName, Sizable as _, StyledExt as _, Theme, TitleBar,
    WindowExt as _, h_flex, v_flex, window_corner_radii,
};
use gpui_kit::{
    Action, Animation, AnimationExt as _, AnyElement, App, AppContext as _, ClipboardItem, Context,
    Decorations, Edges, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement,
    KeyDownEvent, MouseButton, MouseUpEvent, ParentElement as _, PathPromptOptions, Pixels, Render,
    ScrollHandle, ScrollStrategy, SharedString, StatefulInteractiveElement as _, Styled,
    Subscription, UniformListScrollHandle, WeakEntity, Window, WindowBounds, actions, div, img,
    linear_color_stop, linear_gradient, prelude::FluentBuilder as _, px, relative, uniform_list,
};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

actions!(
    aksharam,
    [
        NewTab,
        OpenFile,
        SaveFile,
        SaveFileAs,
        CloseTab,
        NextTab,
        PrevTab,
        FindInTab,
        ReplaceInTab,
        ToggleSidebar,
        ToggleTheme,
        ToggleWordWrap,
        ToggleLineNumbers,
        ToggleIndentGuides,
        ToggleFullscreen,
        OpenSettings,
        ZoomIn,
        ZoomOut,
        ZoomReset,
        QuitApp,
    ]
);

fn action_for_shortcut(action: ShortcutAction) -> Box<dyn Action> {
    match action {
        ShortcutAction::NewTab => Box::new(NewTab),
        ShortcutAction::OpenFile => Box::new(OpenFile),
        ShortcutAction::SaveFile => Box::new(SaveFile),
        ShortcutAction::SaveFileAs => Box::new(SaveFileAs),
        ShortcutAction::CloseTab => Box::new(CloseTab),
        ShortcutAction::NextTab => Box::new(NextTab),
        ShortcutAction::PrevTab => Box::new(PrevTab),
        ShortcutAction::FindInTab => Box::new(FindInTab),
        ShortcutAction::ReplaceInTab => Box::new(ReplaceInTab),
        ShortcutAction::ToggleSidebar => Box::new(ToggleSidebar),
        ShortcutAction::ToggleTheme => Box::new(ToggleTheme),
        ShortcutAction::ToggleWordWrap => Box::new(ToggleWordWrap),
        ShortcutAction::ToggleLineNumbers => Box::new(ToggleLineNumbers),
        ShortcutAction::ToggleIndentGuides => Box::new(ToggleIndentGuides),
        ShortcutAction::ToggleFullscreen => Box::new(ToggleFullscreen),
        ShortcutAction::OpenSettings => Box::new(OpenSettings),
        ShortcutAction::ZoomIn => Box::new(ZoomIn),
        ShortcutAction::ZoomOut => Box::new(ZoomOut),
        ShortcutAction::ZoomReset => Box::new(ZoomReset),
        ShortcutAction::QuitApp => Box::new(QuitApp),
    }
}

pub fn register_keybindings(cx: &mut App) {
    let config = AppConfig::load();
    apply_keybindings(&config.shortcuts, cx, action_for_shortcut);
}

#[derive(Clone)]
struct DraggedTab {
    index: usize,
    title: String,
}

impl Render for DraggedTab {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        h_flex()
            .px_3()
            .py_1p5()
            .rounded(theme.radius)
            .bg(theme.tab_active)
            .border_1()
            .border_color(theme.primary)
            .shadow_md()
            .text_xs()
            .font_medium()
            .text_color(theme.foreground)
            .child(self.title.clone())
    }
}

#[derive(Clone)]
struct DraggedVaultEntry {
    path: PathBuf,
    name: String,
    is_dir: bool,
}

impl Render for DraggedVaultEntry {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        h_flex()
            .px_2p5()
            .py_1()
            .gap_1p5()
            .items_center()
            .rounded(theme.radius)
            .bg(theme.sidebar_accent)
            .border_1()
            .border_color(theme.primary)
            .shadow_md()
            .text_xs()
            .font_medium()
            .text_color(theme.foreground)
            .child(
                Icon::new(if self.is_dir {
                    IconName::Folder
                } else {
                    IconName::FileText
                })
                .size(px(13.))
                .text_color(theme.primary),
            )
            .child(self.name.clone())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum SidebarInlineEdit {
    CreateFile { parent_dir: PathBuf },
    CreateFolder { parent_dir: PathBuf },
    Rename { path: PathBuf, is_dir: bool },
}

pub struct AksharamApp {
    focus_handle: FocusHandle,
    tabs: Vec<TabDocument>,
    active_tab: usize,
    next_tab_seq: u64,
    config: AppConfig,
    sidebar_open: bool,
    session_store: SessionStore,
    _ipc_server: Option<IpcServer>,
    tab_scroll_handle: ScrollHandle,
    vault_scroll_handle: UniformListScrollHandle,
    vault_entries: Vec<VaultEntry>,
    vault_loading: bool,
    vault_scan_epoch: u64,
    vault_watcher: Option<VaultWatcher>,
    vault_search_open: bool,
    vault_search_input: Entity<InputState>,
    vault_search_results: Vec<VaultEntry>,
    vault_search_epoch: u64,
    _vault_search_sub: Subscription,
    expanded_dirs: HashSet<PathBuf>,
    focused_vault_path: Option<PathBuf>,
    sidebar_inline_edit: Option<SidebarInlineEdit>,
    sidebar_inline_input: Option<Entity<InputState>>,
    sidebar_inline_initial: String,
    sidebar_inline_focused: bool,
    _sidebar_inline_sub: Option<Subscription>,
    editing_header_tab: Option<String>,
    header_rename_input: Option<Entity<InputState>>,
    _header_rename_sub: Option<Subscription>,
    _dialog_sub: Option<Subscription>,
    first_run_pending: bool,
    first_run_input: Entity<InputState>,
    first_run_vault_base: Option<PathBuf>,
    first_run_existing_dir: Option<PathBuf>,
    _first_run_sub: Option<Subscription>,
    sidebar_anim_epoch: u64,
    persistence_epoch: u64,
    config_save_epoch: u64,
    window_state_grace_until: Instant,
    _window_bounds_sub: Option<Subscription>,
    cached_mono_font: SharedString,
    file_dialog_open: bool,
    status_hint: Option<SharedString>,
    // Custom compact Find & Replace state
    search_open: bool,
    replace_open: bool,
    search_anim_epoch: u64,
    search_case_sensitive: bool,
    search_whole_word: bool,
    search_input: Entity<InputState>,
    replace_input: Entity<InputState>,
    _search_subs: Vec<Subscription>,
}

impl AksharamApp {
    pub fn new(
        cli_paths: Vec<PathBuf>,
        open_about: bool,
        no_session: bool,
        ipc_server: Option<IpcServer>,
        ipc_rx: Option<async_channel::Receiver<IpcMessage>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let first_run_pending = !no_session && !open_about && AppConfig::is_first_run();
        let config = AppConfig::load();
        let cached_mono_font = cx.theme().mono_font_family.clone();
        apply_config_theme(&config, Some(cached_mono_font.clone()), window, cx);
        apply_animations_preference(config.animations_enabled, cx);
        apply_keybindings(&config.shortcuts, cx, action_for_shortcut);

        let search_input = cx.new(|cx| InputState::new(window, cx).placeholder("Find..."));
        let replace_input = cx.new(|cx| InputState::new(window, cx).placeholder("Replace..."));
        let search_sub = cx.subscribe_in(&search_input, window, |this, _, ev: &InputEvent, _, cx| {
            match ev {
                InputEvent::Change => {
                    this.sync_search_to_active_tab(cx);
                }
                InputEvent::PressEnter { secondary, shift } => {
                    if *secondary || *shift {
                        this.find_previous(cx);
                    } else {
                        this.find_next(cx);
                    }
                }
                _ => {}
            }
        });
        let replace_sub = cx.subscribe_in(
            &replace_input,
            window,
            |this, _, ev: &InputEvent, window, cx| {
                if let InputEvent::PressEnter { .. } = ev {
                    this.replace_current(window, cx);
                }
            },
        );

        let vault_search_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Find files & folders..."));
        let vault_search_sub =
            cx.subscribe_in(&vault_search_input, window, |this, _, ev: &InputEvent, window, cx| {
                match ev {
                    InputEvent::Change => {
                        this.schedule_vault_search(cx);
                    }
                    InputEvent::PressEnter { .. } => {
                        if let Some(first) = this.vault_search_results.first().cloned() {
                            if first.is_dir {
                                this.reveal_vault_dir(&first.path, cx);
                                this.vault_search_open = false;
                                this.focus_active_editor(window, cx);
                            } else {
                                this.open_path(first.path, window, cx);
                            }
                        }
                    }
                    _ => {}
                }
            });

        let first_run_input = cx.new(|cx| {
            let mut s = InputState::new(window, cx).placeholder("Aksharam");
            if first_run_pending {
                s.set_value(brand::APP_NAME, window, cx);
                s.select_all(window, cx);
            }
            s
        });
        let first_run_sub = if first_run_pending {
            Some(cx.subscribe_in(
                &first_run_input,
                window,
                |this, _, ev: &InputEvent, window, cx| match ev {
                    InputEvent::Change => {
                        cx.notify();
                    }
                    InputEvent::PressEnter { .. } => {
                        this.confirm_first_run_create(window, cx);
                    }
                    _ => {}
                },
            ))
        } else {
            None
        };

        let (watch_tx, watch_rx) = async_channel::bounded(1);
        let vault_watcher = VaultWatcher::new(watch_tx).ok();

        let session_store = if no_session {
            SessionStore::disabled()
        } else {
            SessionStore::default_store()
        };
        let sidebar_open = if no_session {
            false
        } else {
            config.sidebar_open
        };
        let window_state_grace_until = if !no_session && config.window_state.maximized {
            Instant::now() + Duration::from_millis(500)
        } else {
            Instant::now()
        };
        let mut app = Self {
            focus_handle: cx.focus_handle(),
            tabs: Vec::new(),
            active_tab: 0,
            next_tab_seq: 1,
            config,
            sidebar_open,
            session_store,
            _ipc_server: ipc_server,
            tab_scroll_handle: ScrollHandle::new(),
            vault_scroll_handle: UniformListScrollHandle::new(),
            vault_entries: Vec::new(),
            vault_loading: false,
            vault_scan_epoch: 0,
            vault_watcher,
            vault_search_open: false,
            vault_search_input,
            vault_search_results: Vec::new(),
            vault_search_epoch: 0,
            _vault_search_sub: vault_search_sub,
            expanded_dirs: HashSet::new(),
            focused_vault_path: None,
            sidebar_inline_edit: None,
            sidebar_inline_input: None,
            sidebar_inline_initial: String::new(),
            sidebar_inline_focused: false,
            _sidebar_inline_sub: None,
            editing_header_tab: None,
            header_rename_input: None,
            _header_rename_sub: None,
            _dialog_sub: None,
            first_run_pending,
            first_run_input,
            first_run_vault_base: None,
            first_run_existing_dir: None,
            _first_run_sub: first_run_sub,
            sidebar_anim_epoch: 0,
            persistence_epoch: 0,
            config_save_epoch: 0,
            window_state_grace_until,
            _window_bounds_sub: None,
            cached_mono_font,
            file_dialog_open: false,
            status_hint: None,
            search_open: false,
            replace_open: false,
            search_anim_epoch: 0,
            search_case_sensitive: false,
            search_whole_word: false,
            search_input,
            replace_input,
            _search_subs: vec![search_sub, replace_sub],
        };

        if app.config.restore_session && app.session_store.is_enabled() {
            app.restore_session(window, cx);
        }

        for path in cli_paths {
            app.open_path_inner(path, false, window, cx);
        }

        if app.tabs.is_empty() && !first_run_pending {
            app.create_implicit_untitled_tab(window, cx);
        } else if !first_run_pending {
            app.focus_active_editor(window, cx);
        }

        if !first_run_pending {
            app.refresh_vault_tree(cx);
        } else {
            let input_focus = app.first_run_input.clone();
            window.defer(cx, move |window, cx| {
                input_focus.update(cx, |s, cx| s.focus(window, cx));
            });
        }

        cx.spawn(async move |this: WeakEntity<Self>, cx| {
            while watch_rx.recv().await.is_ok() {
                cx.background_executor()
                    .timer(Duration::from_millis(220))
                    .await;
                while watch_rx.try_recv().is_ok() {}
                let Ok(_) = this.update(cx, |this, cx| {
                    this.refresh_vault_tree(cx);
                    if this.vault_search_open {
                        this.schedule_vault_search(cx);
                    }
                }) else {
                    break;
                };
            }
        })
        .detach();

        if let Some(rx) = ipc_rx {
            cx.spawn_in(window, async move |this: WeakEntity<Self>, cx| {
                while let Ok(msg) = rx.recv().await {
                    let Ok(_) = this.update_in(cx, |this, window, cx| {
                        this.open_paths(msg.paths, window, cx);
                        if msg.open_about {
                            this.open_settings_dialog_section(
                                SettingsSection::About,
                                window,
                                cx,
                            );
                        }
                        window.activate_window();
                        cx.notify();
                    }) else {
                        break;
                    };
                }
            })
            .detach();
        }

        if app.session_store.is_enabled() {
            let bounds_sub = cx.observe_window_bounds(window, |this, window, cx| {
                if this.capture_window_state(window) {
                    this.schedule_config_save(cx);
                }
            });
            app._window_bounds_sub = Some(bounds_sub);
        }

        let view_weak = cx.entity().downgrade();
        window.on_window_should_close(cx, move |window, cx| {
            let _ = view_weak.update(cx, |this, cx| {
                this.capture_window_state(window);
                this.flush_on_exit(cx);
            });
            true
        });

        if open_about {
            let view_weak = cx.entity().downgrade();
            window.defer(cx, move |window, cx| {
                let _ = view_weak.update(cx, |this, cx| {
                    this.open_settings_dialog_section(SettingsSection::About, window, cx);
                });
            });
        }

        app
    }

    fn refresh_vault_tree(&mut self, cx: &mut Context<Self>) {
        let root = self.config.active_vault_dir();
        if let Some(watcher) = self.vault_watcher.as_mut() {
            watcher.sync_dirs(&root, &self.expanded_dirs);
        }
        let expanded = self.expanded_dirs.clone();
        self.vault_scan_epoch = self.vault_scan_epoch.wrapping_add(1);
        let epoch = self.vault_scan_epoch;
        if self.vault_entries.is_empty() {
            self.vault_loading = true;
        }
        cx.spawn(async move |this: WeakEntity<Self>, cx| {
            let entries = cx
                .background_executor()
                .spawn(async move { scan_vault_tree(&root, &expanded) })
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.vault_scan_epoch == epoch {
                    let changed = this.vault_loading || this.vault_entries != entries;
                    this.vault_entries = entries;
                    this.vault_loading = false;
                    if changed {
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }

    fn schedule_vault_search(&mut self, cx: &mut Context<Self>) {
        let query = self.vault_search_input.read(cx).value().trim().to_string();
        self.vault_search_epoch = self.vault_search_epoch.wrapping_add(1);
        let epoch = self.vault_search_epoch;
        if query.is_empty() {
            self.vault_search_results.clear();
            cx.notify();
            return;
        }
        let root = self.config.active_vault_dir();
        cx.spawn(async move |this: WeakEntity<Self>, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(60))
                .await;
            let results = cx
                .background_executor()
                .spawn(async move { search_vault_entries(&root, &query, 250) })
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.vault_search_epoch == epoch {
                    this.vault_search_results = results;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn reveal_vault_dir(&mut self, dir: &Path, cx: &mut Context<Self>) {
        let root = self.config.active_vault_dir();
        let mut cur = Some(dir);
        while let Some(p) = cur {
            self.expanded_dirs.insert(p.to_path_buf());
            if p == root {
                break;
            }
            cur = p.parent();
        }
        self.refresh_vault_tree(cx);
        cx.notify();
    }

    fn next_stable_id(&mut self) -> String {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        let seq = self.next_tab_seq;
        self.next_tab_seq += 1;
        format!("tab-{nanos}-{seq}")
    }

    fn current_vault_target_dir(&self) -> PathBuf {
        let root = self.config.active_vault_dir();
        resolve_implicit_save_dir(&root, self.focused_vault_path.as_deref())
    }

    fn next_untitled_index_for_dir(&self, dir: &Path) -> usize {
        let mut used: HashSet<usize> = self
            .tabs
            .iter()
            .filter_map(TabDocument::occupied_untitled_index)
            .collect();
        let vault_root = self.config.active_vault_dir();
        let dir_loaded = !self.vault_loading
            && !self.vault_entries.is_empty()
            && (dir == vault_root || self.expanded_dirs.contains(dir));
        if dir_loaded {
            used.extend(existing_untitled_indices_in_entries(&self.vault_entries, dir));
        } else {
            used.extend(existing_untitled_indices_in_dir(dir));
        }
        lowest_unused_untitled_index(used)
    }

    fn create_implicit_untitled_tab(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> usize {
        let dir = self.current_vault_target_dir();
        let untitled_index = self.next_untitled_index_for_dir(&dir);
        let idx = self.create_new_tab(None, None, Some(dir), None, "", false, window, cx);
        if let Some(tab) = self.tabs.get_mut(idx) {
            tab.untitled_index = Some(untitled_index);
        }
        idx
    }

    #[allow(clippy::too_many_arguments)]
    fn create_new_tab(
        &mut self,
        id: Option<String>,
        file_path: Option<PathBuf>,
        pending_save_dir: Option<PathBuf>,
        custom_title: Option<String>,
        content: &str,
        dirty: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> usize {
        let id = id.unwrap_or_else(|| self.next_stable_id());
        let untitled_index = None;

        let is_md = crate::markdown::is_markdown_path(file_path.as_deref())
            || (file_path.is_none()
                && custom_title
                    .as_deref()
                    .is_some_and(crate::markdown::is_markdown_title));
        let word_wrap = self.config.word_wrap;
        let show_line_numbers = self.config.show_line_numbers;
        let show_indent_guides = self.config.show_indent_guides;
        let editor = cx.new(|cx| {
            let mut state = EditorState::new(window, cx)
                .searchable(false)
                .language(if is_md { "markdown" } else { "plaintext" })
                .soft_wrap(word_wrap)
                .line_number(show_line_numbers)
                .indent_guides(show_indent_guides)
                .placeholder("Start writing...");
            state.set_highlighter_factory(markdown_highlighter_factory(), cx);
            let editor_id = cx.entity_id();
            state.set_scrollbar_renderer(Some(std::rc::Rc::new(move |ctx, _, _| {
                EdgeScrollbar::vertical(("editor-edge-scrollbar", editor_id), ctx.clone())
                    .both_axes(ctx.axis() == ScrollbarAxis::Both)
                    .viewport_bounds(ctx.viewport_bounds())
                    .content_size(ctx.content_size())
                    .bottom_inset(px(28.))
                    .right_edge_slop(px(10.))
                    .into_any_element()
            })));
            if !content.is_empty() {
                state.set_value(content, window, cx);
            }
            state.on_context_menu(std::rc::Rc::new(|_, capabilities, position, window, cx| {
                default_context_menu(NativeMenu::new(), capabilities).show(position, window, cx);
            }));
            state
        });

        let subscription = cx.subscribe(&editor, {
            let tab_id = id.clone();
            move |this, _, ev: &InputEvent, cx| match ev {
                InputEvent::Change => {
                    this.on_tab_edited(&tab_id, cx);
                }
                InputEvent::Focus | InputEvent::Blur => {
                    if let Some(tab) = this.tabs.iter_mut().find(|t| t.id == tab_id) {
                        tab.refresh_stats(cx);
                        cx.notify();
                    }
                }
                _ => {}
            }
        });

        let observe_subscription = cx.observe(&editor, {
            let tab_id = id.clone();
            move |this, _, cx| {
                if let Some(tab) = this.tabs.iter_mut().find(|t| t.id == tab_id) {
                    let prev = (tab.stats.cursor_line, tab.stats.cursor_col);
                    tab.refresh_cursor(cx);
                    let next_fade = tab.bottom_fade_alpha(cx);
                    let fade_changed = (next_fade - tab.last_bottom_fade_alpha).abs() > 0.005;
                    if fade_changed {
                        tab.last_bottom_fade_alpha = next_fade;
                    }
                    if (tab.stats.cursor_line, tab.stats.cursor_col) != prev || fade_changed {
                        cx.notify();
                    }
                }
            }
        });

        let mut tab = TabDocument {
            id,
            file_path,
            pending_save_dir,
            untitled_index,
            custom_title,
            editor,
            dirty,
            deferred_load: false,
            suppress_change: false,
            edit_revision: if dirty { 1 } else { 0 },
            last_disk_save_revision: 0,
            persisted_draft_hash: None,
            stats: Default::default(),
            last_bottom_fade_alpha: 0.0,
            _subscription: subscription,
            _observe_subscription: observe_subscription,
        };
        tab.refresh_stats(cx);

        self.tabs.push(tab);
        let idx = self.tabs.len() - 1;
        self.active_tab = idx;
        self.cancel_header_rename();
        self.focus_active_editor(window, cx);
        cx.notify();
        idx
    }

    fn on_tab_edited(&mut self, tab_id: &str, cx: &mut Context<Self>) {
        if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == tab_id) {
            if tab.suppress_change {
                tab.suppress_change = false;
                return;
            }
            tab.deferred_load = false;
            tab.edit_revision += 1;
            tab.dirty = true;
            tab.refresh_stats(cx);
            self.status_hint = None;
            self.schedule_debounced_persistence(cx);
            cx.notify();
        }
    }

    fn schedule_config_save(&mut self, cx: &mut Context<Self>) {
        if self.first_run_pending {
            return;
        }
        self.config_save_epoch = self.config_save_epoch.wrapping_add(1);
        let epoch = self.config_save_epoch;
        let snapshot = self.config.clone();
        cx.spawn(async move |this: WeakEntity<Self>, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(350))
                .await;
            let should_write = this
                .read_with(cx, |this, _| this.config_save_epoch == epoch)
                .unwrap_or(false);
            if should_write {
                cx.background_executor()
                    .spawn(async move {
                        let _ = snapshot.save();
                    })
                    .await;
            }
        })
        .detach();
    }

    fn schedule_debounced_persistence(&mut self, cx: &mut Context<Self>) {
        self.persistence_epoch = self.persistence_epoch.wrapping_add(1);
        let epoch = self.persistence_epoch;
        let delay = Duration::from_millis(self.config.auto_save_delay_ms.max(500));

        cx.spawn(async move |this: WeakEntity<Self>, cx| {
            cx.background_executor().timer(delay).await;
            let _ = this.update(cx, |this, cx| {
                if this.persistence_epoch == epoch {
                    this.run_auto_save_and_session_flush(cx);
                }
            });
        })
        .detach();
    }

    fn run_auto_save_and_session_flush(&mut self, cx: &mut Context<Self>) {
        if self.config.auto_save {
            let mut auto_saved_count = 0usize;
            let mut vault_changed = false;
            for tab in &mut self.tabs {
                if let Some(path) = tab.file_path.clone()
                    && !tab.deferred_load
                    && tab.dirty
                    && tab.edit_revision != tab.last_disk_save_revision
                {
                    let content = tab.text_string(cx);
                    if atomic_write(&path, content.as_bytes()).is_ok() {
                        tab.mark_clean_on_disk();
                        self.session_store.remove_draft(&tab.id);
                        tab.persisted_draft_hash = None;
                        auto_saved_count += 1;
                    }
                } else if tab.file_path.is_none()
                    && let Some(dir) = tab.pending_save_dir.clone()
                {
                    let content = tab.text_string(cx);
                    // Only materialize an implicit Untitled tab once it contains data.
                    if !content.is_empty() && fs::create_dir_all(&dir).is_ok() {
                        let target = unique_target_path(&dir, &tab.suggested_save_name());
                        if atomic_write(&target, content.as_bytes()).is_ok() {
                            tab.file_path = Some(target);
                            tab.pending_save_dir = None;
                            tab.custom_title = None;
                            tab.untitled_index = None;
                            tab.mark_clean_on_disk();
                            self.session_store.remove_draft(&tab.id);
                            tab.persisted_draft_hash = None;
                            auto_saved_count += 1;
                            vault_changed = true;
                        }
                    }
                }
            }
            if vault_changed {
                self.refresh_vault_tree(cx);
            }
            if auto_saved_count > 0 {
                self.status_hint = Some("Auto-saved".into());
            }
        }

        if self.config.restore_session {
            self.persist_session_snapshot(cx);
        }
        cx.notify();
    }

    fn persist_session_snapshot(&mut self, cx: &App) {
        if !self.config.restore_session || !self.session_store.is_enabled() {
            return;
        }
        let mut session_tabs = Vec::with_capacity(self.tabs.len());
        for tab in &mut self.tabs {
            let (cursor_line, cursor_col) = tab.cursor_position(cx);
            let needs_draft = tab.dirty || tab.file_path.is_none();
            let (draft_hash, has_draft) = if needs_draft {
                let text = tab.text_string(cx);
                if tab.file_path.is_none()
                    && !tab.dirty
                    && text.is_empty()
                    && tab.custom_title.is_none()
                {
                    self.session_store.remove_draft(&tab.id);
                    tab.persisted_draft_hash = None;
                    (None, false)
                } else {
                    match self.session_store.persist_draft_if_needed(
                        &tab.id,
                        &text,
                        tab.persisted_draft_hash,
                    ) {
                        Ok((hash, _)) => {
                            tab.persisted_draft_hash = Some(hash);
                            (Some(hash), true)
                        }
                        Err(_) => (tab.persisted_draft_hash, false),
                    }
                }
            } else {
                self.session_store.remove_draft(&tab.id);
                tab.persisted_draft_hash = None;
                (None, false)
            };

            session_tabs.push(SessionTab {
                id: tab.id.clone(),
                file_path: tab.file_path.clone(),
                pending_save_dir: tab.pending_save_dir.clone(),
                untitled_index: tab.untitled_index,
                custom_title: tab.custom_title.clone(),
                dirty: tab.dirty,
                cursor_line,
                cursor_col,
                draft_hash,
                has_draft,
            });
        }

        let active_tab_id = self.tabs.get(self.active_tab).map(|t| t.id.clone());
        let manifest = SessionManifest {
            active_tab_id,
            tabs: session_tabs,
        };
        let _ = self.session_store.save_manifest(&manifest);
    }

    fn capture_window_state(&mut self, window: &Window) -> bool {
        if !self.session_store.is_enabled() {
            return false;
        }
        let wb = window.window_bounds();
        let (maximized, fullscreen, bounds) = match wb {
            WindowBounds::Maximized(b) => (true, false, b),
            WindowBounds::Fullscreen(b) => (false, true, b),
            WindowBounds::Windowed(b) => (false, false, b),
        };
        if maximized {
            self.window_state_grace_until = Instant::now();
        } else if Instant::now() < self.window_state_grace_until {
            // Avoid overwriting `maximized = true` from a transient pre-maximize Wayland configure.
            return false;
        }
        let w: f32 = bounds.size.width.into();
        let h: f32 = bounds.size.height.into();
        self.config
            .window_state
            .update_from_bounds(maximized, fullscreen, w, h)
    }

    fn flush_on_exit(&mut self, cx: &mut Context<Self>) {
        self.run_auto_save_and_session_flush(cx);
        if !self.first_run_pending {
            let _ = self.config.save();
        }
        self._ipc_server = None;
    }

    fn restore_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(manifest) = self.session_store.load_manifest() else {
            return;
        };

        let active_pos = manifest
            .active_tab_id
            .as_deref()
            .and_then(|id| manifest.tabs.iter().position(|t| t.id == id))
            .unwrap_or(0);
        let mut restored_active = 0usize;
        let mut deferred_jobs: Vec<(String, PathBuf, usize, usize)> = Vec::new();

        for (manifest_ix, saved) in manifest.tabs.into_iter().enumerate() {
            let is_active = manifest_ix == active_pos;
            let draft_content = if saved.has_draft {
                self.session_store.load_draft(&saved.id)
            } else {
                None
            };

            let defer_file_read = !is_active && draft_content.is_none() && saved.file_path.is_some();
            let (content, dirty, valid) = if let Some(draft) = draft_content {
                (draft, saved.dirty, true)
            } else if defer_file_read {
                (String::new(), false, true)
            } else if let Some(path) = &saved.file_path {
                match fs::read_to_string(path) {
                    Ok(disk) => (disk, false, true),
                    Err(_) => (String::new(), false, false),
                }
            } else {
                (String::new(), false, true)
            };

            if !valid {
                continue;
            }

            let pending_save_dir = if saved.file_path.is_none() {
                saved
                    .pending_save_dir
                    .or_else(|| Some(self.config.active_vault_dir()))
            } else {
                None
            };
            let saved_id = saved.id.clone();
            let saved_path = saved.file_path.clone();
            let idx = self.create_new_tab(
                Some(saved.id),
                saved.file_path,
                pending_save_dir,
                saved.custom_title,
                &content,
                dirty,
                window,
                cx,
            );
            if let Some(tab) = self.tabs.get_mut(idx) {
                tab.untitled_index = saved.untitled_index;
                tab.persisted_draft_hash = saved.draft_hash;
                if defer_file_read {
                    tab.deferred_load = true;
                    if let Some(path) = saved_path {
                        deferred_jobs.push((saved_id, path, saved.cursor_line, saved.cursor_col));
                    }
                } else {
                    tab.set_cursor_position(saved.cursor_line, saved.cursor_col, window, cx);
                    tab.refresh_stats(cx);
                }
            }
            if is_active {
                restored_active = idx;
            }
        }

        if !self.tabs.is_empty() {
            self.active_tab = restored_active.min(self.tabs.len() - 1);
            if let Some(path) = self.tabs[self.active_tab].file_path.clone()
                && path.starts_with(self.config.active_vault_dir())
            {
                self.focused_vault_path = Some(path);
            }
            self.focus_active_editor(window, cx);
        }

        if !deferred_jobs.is_empty() {
            cx.spawn_in(window, async move |this: WeakEntity<Self>, cx| {
                let loaded = cx
                    .background_executor()
                    .spawn(async move {
                        deferred_jobs
                            .into_iter()
                            .map(|(id, path, line, col)| {
                                (id, line, col, fs::read_to_string(&path).ok())
                            })
                            .collect::<Vec<_>>()
                    })
                    .await;
                let _ = this.update_in(cx, |this, window, cx| {
                    let mut changed = false;
                    for (id, line, col, content_opt) in loaded {
                        let Some(pos) = this.tabs.iter().position(|t| t.id == id) else {
                            continue;
                        };
                        if !this.tabs[pos].deferred_load
                            || this.tabs[pos].dirty
                            || this.tabs[pos].edit_revision != 0
                        {
                            continue;
                        }
                        match content_opt {
                            Some(disk) => {
                                this.tabs[pos].suppress_change = true;
                                let editor = this.tabs[pos].editor.clone();
                                editor.update(cx, |state, cx| {
                                    state.set_value(&disk, window, cx);
                                });
                                if let Some(tab) = this.tabs.get_mut(pos) {
                                    tab.suppress_change = false;
                                    tab.deferred_load = false;
                                    tab.dirty = false;
                                    tab.edit_revision = 0;
                                    tab.last_disk_save_revision = 0;
                                    tab.set_cursor_position(line, col, window, cx);
                                    tab.refresh_stats(cx);
                                }
                                changed = true;
                            }
                            None => {
                                this.tabs.remove(pos);
                                if this.active_tab >= this.tabs.len() {
                                    this.active_tab = this.tabs.len().saturating_sub(1);
                                } else if pos < this.active_tab {
                                    this.active_tab -= 1;
                                }
                                changed = true;
                            }
                        }
                    }
                    if changed {
                        cx.notify();
                    }
                });
            })
            .detach();
        }
    }

    fn active_tab(&self) -> Option<&TabDocument> {
        self.tabs.get(self.active_tab)
    }

    fn focus_active_editor(&self, window: &mut Window, cx: &mut App) {
        if let Some(tab) = self.active_tab() {
            tab.editor.update(cx, |editor, cx| {
                editor.focus(window, cx);
            });
        }
    }

    fn switch_to_tab(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if index < self.tabs.len() {
            if let Some(prev) = self.tabs.get(self.active_tab) {
                prev.editor.update(cx, |editor, cx| editor.close_search(cx));
            }
            self.active_tab = index;
            if let Some(path) = self.tabs[index].file_path.clone()
                && path.starts_with(self.config.active_vault_dir())
            {
                self.focused_vault_path = Some(path);
            }
            self.cancel_header_rename();
            if self.search_open {
                self.sync_search_to_active_tab(cx);
            }
            self.persist_session_snapshot(cx);
            self.focus_active_editor(window, cx);
            cx.notify();
        }
    }

    // --- Compact Floating Find & Replace ---

    fn open_find_bar(&mut self, replace: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !self.search_open {
            self.search_anim_epoch = self.search_anim_epoch.wrapping_add(1);
        }
        self.search_open = true;
        self.replace_open = replace;
        if let Some(tab) = self.active_tab() {
            let selected = tab.editor.read(cx).selected_text().to_string();
            if !selected.is_empty() && !selected.contains('\n') {
                self.search_input.update(cx, |s, cx| {
                    s.set_value(&selected, window, cx);
                });
            }
        }
        self.sync_search_to_active_tab(cx);
        let focus_replace = replace && !self.search_input.read(cx).value().is_empty();
        let target_input = if focus_replace {
            &self.replace_input
        } else {
            &self.search_input
        };
        target_input.update(cx, |s, cx| {
            s.focus(window, cx);
            s.select_all(window, cx);
        });
        cx.notify();
    }

    fn close_find_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.search_open {
            return;
        }
        self.search_open = false;
        self.replace_open = false;
        for tab in &self.tabs {
            tab.editor.update(cx, |editor, cx| editor.close_search(cx));
        }
        self.focus_active_editor(window, cx);
        cx.notify();
    }

    fn sync_search_to_active_tab(&mut self, cx: &mut Context<Self>) {
        let query = self.search_input.read(cx).value().to_string();
        let case_insensitive = !self.search_case_sensitive;
        let whole_word = self.search_whole_word;
        if let Some(tab) = self.active_tab() {
            tab.editor.update(cx, |editor, cx| {
                if query.is_empty() {
                    editor.close_search(cx);
                } else {
                    editor.set_search_query(query, case_insensitive, cx);
                    editor.set_search_whole_word(whole_word, cx);
                }
            });
        }
        cx.notify();
    }

    fn find_next(&mut self, cx: &mut Context<Self>) {
        if let Some(tab) = self.active_tab() {
            tab.editor.update(cx, |editor, cx| {
                editor.next_search_match(cx);
            });
        }
        cx.notify();
    }

    fn find_previous(&mut self, cx: &mut Context<Self>) {
        if let Some(tab) = self.active_tab() {
            tab.editor.update(cx, |editor, cx| {
                editor.previous_search_match(cx);
            });
        }
        cx.notify();
    }

    fn replace_current(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let replacement = self.replace_input.read(cx).value().to_string();
        if let Some(tab) = self.active_tab() {
            let replaced = tab.editor.update(cx, |editor, cx| {
                editor.replace_current_search_match(&replacement, window, cx)
            });
            if replaced {
                self.status_hint = Some("Replaced match".into());
            }
        }
        cx.notify();
    }

    fn replace_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let replacement = self.replace_input.read(cx).value().to_string();
        if let Some(tab) = self.active_tab() {
            let count = tab.editor.update(cx, |editor, cx| {
                editor.replace_all_search_matches(&replacement, window, cx)
            });
            self.status_hint = Some(if count == 1 {
                "Replaced 1 match".into()
            } else {
                format!("Replaced {count} matches").into()
            });
        }
        cx.notify();
    }

    fn search_match_counts(&self, cx: &App) -> (usize, usize) {
        let Some(tab) = self.active_tab() else {
            return (0, 0);
        };
        let editor = tab.editor.read(cx);
        let session = editor.search_session();
        let total = session.matcher.matched_ranges().len();
        if total == 0 {
            (0, 0)
        } else {
            (session.matcher.current_match_index() + 1, total)
        }
    }

    fn render_find_bar(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let query_empty = self.search_input.read(cx).value().is_empty();
        let (current_match, total_matches) = self.search_match_counts(cx);
        let match_label = if query_empty {
            String::new()
        } else if total_matches == 0 {
            "0/0".to_string()
        } else {
            format!("{current_match}/{total_matches}")
        };

        let bar = v_flex()
            .id("floating-find-bar")
            .occlude()
            .absolute()
            .top_3()
            .right_4()
            .w(px(404.))
            .p_2()
            .gap_1p5()
            .rounded(theme.radius_lg)
            .bg(theme.tab_bar)
            .border_1()
            .border_color(theme.border)
            .shadow_md()
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                if ev.keystroke.key == "escape" {
                    cx.stop_propagation();
                    this.close_find_bar(window, cx);
                }
            }))
            .child(
                h_flex()
                    .gap_1()
                    .items_center()
                    .child(
                        Button::new("find-toggle-replace")
                            .ghost()
                            .xsmall()
                            .cursor_pointer()
                            .icon(
                                Icon::new(if self.replace_open {
                                    IconName::ChevronDown
                                } else {
                                    IconName::ChevronRight
                                })
                                .size(px(14.)),
                            )
                            .tooltip("Toggle Replace")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.replace_open = !this.replace_open;
                                let target_input = if this.replace_open {
                                    &this.replace_input
                                } else {
                                    &this.search_input
                                };
                                target_input.update(cx, |s, cx| {
                                    s.focus(window, cx);
                                    s.select_all(window, cx);
                                });
                                cx.notify();
                            })),
                    )
                    .child(
                        nice_input_box(&self.search_input, true, window, cx)
                            .flex_1()
                            .min_w_0(),
                    )
                    .when(!match_label.is_empty(), |this| {
                        this.child(
                            div()
                                .min_w(px(36.))
                                .px_1()
                                .text_xs()
                                .text_center()
                                .text_color(if total_matches == 0 {
                                    theme.muted_foreground
                                } else {
                                    theme.foreground
                                })
                                .child(match_label),
                        )
                    })
                    .child(
                        Button::new("find-case")
                            .xsmall()
                            .cursor_pointer()
                            .with_variant(if self.search_case_sensitive {
                                gpui_kit::component::button::ButtonVariant::Primary
                            } else {
                                gpui_kit::component::button::ButtonVariant::Ghost
                            })
                            .label("Aa")
                            .tooltip("Match Case")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.search_case_sensitive = !this.search_case_sensitive;
                                this.sync_search_to_active_tab(cx);
                            })),
                    )
                    .child(
                        Button::new("find-word")
                            .xsmall()
                            .cursor_pointer()
                            .with_variant(if self.search_whole_word {
                                gpui_kit::component::button::ButtonVariant::Primary
                            } else {
                                gpui_kit::component::button::ButtonVariant::Ghost
                            })
                            .label("ab")
                            .tooltip("Match Whole Word")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.search_whole_word = !this.search_whole_word;
                                this.sync_search_to_active_tab(cx);
                            })),
                    )
                    .child(
                        Button::new("find-prev")
                            .ghost()
                            .xsmall()
                            .cursor_pointer()
                            .icon(Icon::new(IconName::ChevronUp).size(px(14.)))
                            .tooltip("Previous Match (Shift+Enter)")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.find_previous(cx);
                            })),
                    )
                    .child(
                        Button::new("find-next")
                            .ghost()
                            .xsmall()
                            .cursor_pointer()
                            .icon(Icon::new(IconName::ChevronDown).size(px(14.)))
                            .tooltip("Next Match (Enter)")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.find_next(cx);
                            })),
                    )
                    .child(
                        Button::new("find-close")
                            .ghost()
                            .xsmall()
                            .cursor_pointer()
                            .icon(Icon::new(IconName::Close).size(px(14.)))
                            .tooltip("Close (Esc)")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.close_find_bar(window, cx);
                            })),
                    ),
            )
            .when(self.replace_open, |this| {
                this.child(
                    h_flex()
                        .gap_1()
                        .items_center()
                        .child(div().w(px(22.)).flex_shrink_0())
                        .child(
                            nice_input_box(&self.replace_input, true, window, cx)
                                .flex_1()
                                .min_w_0(),
                        )
                        .child(
                            Button::new("find-replace-one")
                                .secondary()
                                .xsmall()
                                .cursor_pointer()
                                .label("Replace")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.replace_current(window, cx);
                                })),
                        )
                        .child(
                            Button::new("find-replace-all")
                                .secondary()
                                .xsmall()
                                .cursor_pointer()
                                .label("All")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.replace_all(window, cx);
                                })),
                        ),
                )
            });

        if self.config.animations_enabled && self.search_anim_epoch > 0 {
            bar.with_animation(
                ("find-bar-in", self.search_anim_epoch),
                Animation::new(Duration::from_millis(160)).with_easing(ease_out_cubic),
                |this, delta| this.opacity(0.2 + 0.8 * delta).mt(px(-6.0 * (1.0 - delta))),
            )
            .into_any_element()
        } else {
            bar.into_any_element()
        }
    }

    fn open_files_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.file_dialog_open {
            return;
        }
        self.file_dialog_open = true;

        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Open File".into()),
        });

        cx.spawn_in(window, async move |this: WeakEntity<Self>, cx| {
            let result = rx.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.file_dialog_open = false;
                if let Ok(Ok(Some(paths))) = result {
                    this.open_paths(paths, window, cx);
                }
            });
        })
        .detach();
    }

    fn open_paths(&mut self, paths: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        let mut needs_refresh = false;
        for path in paths {
            needs_refresh |= self.open_path_inner(path, false, window, cx);
        }
        if needs_refresh {
            self.refresh_vault_tree(cx);
        }
    }

    fn open_path(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.open_path_inner(path, true, window, cx);
    }

    fn open_path_inner(
        &mut self,
        path: PathBuf,
        refresh_vault: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if let Some(existing_idx) = self
            .tabs
            .iter()
            .position(|t| t.file_path.as_ref() == Some(&path))
        {
            self.switch_to_tab(existing_idx, window, cx);
            return false;
        }

        match fs::read_to_string(&path) {
            Ok(content) => {
                if self.tabs.len() == 1
                    && self.tabs[0].file_path.is_none()
                    && !self.tabs[0].dirty
                    && self.tabs[0].custom_title.is_none()
                    && self.tabs[0].text_string(cx).is_empty()
                {
                    let old_id = self.tabs[0].id.clone();
                    self.session_store.remove_draft(&old_id);
                    self.tabs.clear();
                }
                self.create_new_tab(None, Some(path.clone()), None, None, &content, false, window, cx);
                let vault_root = self.config.active_vault_dir();
                if path.starts_with(&vault_root) {
                    self.focused_vault_path = Some(path.clone());
                }
                if self.config.record_saved_file_dir(&path) {
                    self.schedule_config_save(cx);
                }
                let needs_refresh = should_refresh_vault_on_open(
                    &path,
                    &vault_root,
                    &self.expanded_dirs,
                    &self.vault_entries,
                );
                if refresh_vault && needs_refresh {
                    self.refresh_vault_tree(cx);
                }
                self.persist_session_snapshot(cx);
                let file_name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("file");
                self.status_hint = Some(format!("Opened {file_name}").into());
                needs_refresh
            }
            Err(err) => {
                window.push_notification(
                    format!("Could not open {}: {err}", path.display()),
                    cx,
                );
                false
            }
        }
    }

    fn save_tab(
        &mut self,
        index: usize,
        force_prompt: bool,
        close_after: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(tab) = self.tabs.get(index) else {
            return;
        };
        if tab.deferred_load {
            return;
        }
        let existing_path = tab.file_path.clone();
        let pending_dir = tab.pending_save_dir.clone();
        let suggested = tab.suggested_save_name();
        let tab_id = tab.id.clone();

        if let Some(ref path) = existing_path
            && !force_prompt
        {
            if self.write_tab_to_path(&tab_id, path.clone(), window, cx) && close_after {
                if let Some(ix) = self.tabs.iter().position(|t| t.id == tab_id) {
                    self.force_close_tab(ix, window, cx);
                }
            }
            return;
        }

        if existing_path.is_none() && !force_prompt {
            let content = tab.text_string(cx);
            let has_custom_title = tab
                .custom_title
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty());
            if content.is_empty() && !has_custom_title {
                self.status_hint = Some("Empty Untitled tab (edit or rename to save)".into());
                cx.notify();
                return;
            }
            let dir = pending_dir.unwrap_or_else(|| self.current_vault_target_dir());
            if let Err(err) = fs::create_dir_all(&dir) {
                window.push_notification(
                    format!("Failed to access folder {}: {err}", dir.display()),
                    cx,
                );
                return;
            }
            let target = unique_target_path(&dir, &suggested);
            if self.write_tab_to_path(&tab_id, target, window, cx) && close_after {
                if let Some(ix) = self.tabs.iter().position(|t| t.id == tab_id) {
                    self.force_close_tab(ix, window, cx);
                }
            }
            return;
        }

        if self.file_dialog_open {
            return;
        }
        self.file_dialog_open = true;

        let initial_dir = existing_path
            .as_ref()
            .and_then(|p| p.parent())
            .filter(|d| d.is_dir())
            .map(PathBuf::from)
            .or_else(|| pending_dir.filter(|d| d.is_dir()))
            .unwrap_or_else(|| self.config.preferred_save_dir());

        let rx = cx.prompt_for_new_path(&initial_dir, Some(&suggested));
        cx.spawn_in(window, async move |this: WeakEntity<Self>, cx| {
            let result = rx.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.file_dialog_open = false;
                if let Ok(Ok(Some(chosen_path))) = result
                    && this.write_tab_to_path(&tab_id, chosen_path, window, cx)
                    && close_after
                {
                    if let Some(ix) = this.tabs.iter().position(|t| t.id == tab_id) {
                        this.force_close_tab(ix, window, cx);
                    }
                }
            });
        })
        .detach();
    }

    fn write_tab_to_path(
        &mut self,
        tab_id: &str,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(idx) = self.tabs.iter().position(|t| t.id == tab_id) else {
            return false;
        };
        let content = self.tabs[idx].text_string(cx);
        match atomic_write(&path, content.as_bytes()) {
            Ok(()) => {
                self.tabs[idx].file_path = Some(path.clone());
                self.tabs[idx].pending_save_dir = None;
                self.tabs[idx].untitled_index = None;
                self.tabs[idx].custom_title = None;
                self.tabs[idx].sync_markdown_mode(cx);
                self.tabs[idx].mark_clean_on_disk();
                self.tabs[idx].persisted_draft_hash = None;
                self.session_store.remove_draft(tab_id);

                if self.config.record_saved_file_dir(&path) {
                    self.schedule_config_save(cx);
                }
                self.refresh_vault_tree(cx);
                self.persist_session_snapshot(cx);
                let file_name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("file");
                self.status_hint = Some(format!("Saved {file_name}").into());
                cx.notify();
                true
            }
            Err(err) => {
                window.push_notification(
                    format!("Failed to save {}: {err}", path.display()),
                    cx,
                );
                false
            }
        }
    }

    fn request_close_tab(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.get(index) else {
            return;
        };

        let is_empty_untitled = tab.file_path.is_none() && tab.text_string(cx).is_empty();
        if !tab.dirty || is_empty_untitled {
            self.force_close_tab(index, window, cx);
            return;
        }

        let title = tab.display_title();
        let tab_id = tab.id.clone();
        let view = cx.entity().clone();

        window.open_dialog(cx, move |dialog, _, cx| {
            let view_save = view.clone();
            let view_discard = view.clone();
            let id_save = tab_id.clone();
            let id_discard = tab_id.clone();

            dialog
                .title("Unsaved Changes")
                .w(px(420.))
                .rounded(cx.theme().radius_lg)
                .overflow_hidden()
                .entrance(DialogEntrance::Fade)
                .centered()
                .child(
                    v_flex().gap_2().child(Label::new(format!(
                        "Save changes to \"{title}\" before closing?"
                    ))),
                )
                .footer(
                    DialogFooter::new()
                        .child(
                            Button::new("cancel-close")
                                .ghost()
                                .cursor_pointer()
                                .label("Cancel")
                                .on_click(|_, window, cx| {
                                    window.close_dialog(cx);
                                }),
                        )
                        .child(
                            Button::new("discard-close")
                                .danger()
                                .cursor_pointer()
                                .label("Don't Save")
                                .on_click(move |_, window, cx| {
                                    window.close_dialog(cx);
                                    view_discard.update(cx, |this, cx| {
                                        if let Some(ix) =
                                            this.tabs.iter().position(|t| t.id == id_discard)
                                        {
                                            this.force_close_tab(ix, window, cx);
                                        }
                                    });
                                }),
                        )
                        .child(
                            Button::new("save-close")
                                .primary()
                                .cursor_pointer()
                                .label("Save")
                                .on_click(move |_, window, cx| {
                                    window.close_dialog(cx);
                                    view_save.update(cx, |this, cx| {
                                        if let Some(ix) =
                                            this.tabs.iter().position(|t| t.id == id_save)
                                        {
                                            this.save_tab(ix, false, true, window, cx);
                                        }
                                    });
                                }),
                        ),
                )
        });
    }

    fn force_close_tab(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if index >= self.tabs.len() {
            return;
        }
        let removed = self.tabs.remove(index);
        self.session_store.remove_draft(&removed.id);
        if self.editing_header_tab.as_deref() == Some(removed.id.as_str()) {
            self.cancel_header_rename();
        }

        if self.tabs.is_empty() {
            self.create_implicit_untitled_tab(window, cx);
        } else {
            if self.active_tab >= self.tabs.len() {
                self.active_tab = self.tabs.len() - 1;
            }
            self.focus_active_editor(window, cx);
        }
        self.persist_session_snapshot(cx);
        cx.notify();
    }

    fn close_other_tabs(&mut self, keep_index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if keep_index >= self.tabs.len() {
            return;
        }
        let keep_id = self.tabs[keep_index].id.clone();
        let mut idx = 0;
        while idx < self.tabs.len() {
            if self.tabs[idx].id != keep_id && !self.tabs[idx].dirty {
                let removed = self.tabs.remove(idx);
                self.session_store.remove_draft(&removed.id);
            } else {
                idx += 1;
            }
        }
        self.active_tab = self
            .tabs
            .iter()
            .position(|t| t.id == keep_id)
            .unwrap_or(0);
        self.focus_active_editor(window, cx);
        self.persist_session_snapshot(cx);
        cx.notify();
    }

    fn move_tab(&mut self, from: usize, to: usize, cx: &mut Context<Self>) {
        if from == to || from >= self.tabs.len() || to >= self.tabs.len() {
            return;
        }
        let active_id = self.tabs.get(self.active_tab).map(|t| t.id.clone());
        let moved = self.tabs.remove(from);
        self.tabs.insert(to, moved);
        if let Some(id) = active_id
            && let Some(new_active) = self.tabs.iter().position(|t| t.id == id)
        {
            self.active_tab = new_active;
        }
        self.persist_session_snapshot(cx);
        cx.notify();
    }

    // --- Inline Header Filename Editing ---

    fn begin_header_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.active_tab() else {
            return;
        };
        let tab_id = tab.id.clone();
        let current_title = tab.display_title();

        let input = cx.new(|cx| {
            let mut state = InputState::new(window, cx);
            state.set_value(&current_title, window, cx);
            state.focus(window, cx);
            state.select_all(window, cx);
            state
        });

        let sub = cx.subscribe_in(&input, window, |this, _, ev: &InputEvent, window, cx| {
            match ev {
                InputEvent::PressEnter { .. } | InputEvent::Blur => {
                    this.commit_header_rename(window, cx);
                }
                _ => {}
            }
        });

        self.editing_header_tab = Some(tab_id);
        self.header_rename_input = Some(input);
        self._header_rename_sub = Some(sub);
        cx.notify();
    }

    fn cancel_header_rename(&mut self) {
        self.editing_header_tab = None;
        self.header_rename_input = None;
        self._header_rename_sub = None;
    }

    fn apply_tab_rename(
        &mut self,
        tab_id: &str,
        raw_name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let trimmed = raw_name.trim().to_string();
        if trimmed.is_empty() {
            return false;
        }
        let Some(idx) = self.tabs.iter().position(|t| t.id == tab_id) else {
            return false;
        };

        if let Some(old_path) = self.tabs[idx].file_path.clone() {
            match rename_entry(&old_path, &trimmed) {
                Ok(new_path) => {
                    self.tabs[idx].file_path = Some(new_path.clone());
                    let display = new_path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or(&trimmed)
                        .to_string();
                    self.status_hint = Some(format!("Renamed to {display}").into());
                    self.refresh_vault_tree(cx);
                    self.persist_session_snapshot(cx);
                    cx.notify();
                    true
                }
                Err(err) => {
                    window.push_notification(format!("Rename failed: {err}"), cx);
                    false
                }
            }
        } else {
            match validate_entry_name(&trimmed) {
                Ok(clean) => {
                    if clean == self.tabs[idx].display_title()
                        && self.tabs[idx].text_string(cx).is_empty()
                    {
                        return true;
                    }
                    let dir = self.tabs[idx]
                        .pending_save_dir
                        .clone()
                        .unwrap_or_else(|| self.current_vault_target_dir());
                    let target = dir.join(&clean);
                    if target.exists() {
                        window.push_notification(
                            format!("\"{clean}\" already exists in this folder"),
                            cx,
                        );
                        return false;
                    }
                    if let Err(err) = fs::create_dir_all(&dir)
                        .map_err(anyhow::Error::from)
                        .and_then(|()| {
                            atomic_write(&target, self.tabs[idx].text_string(cx).as_bytes())
                        })
                    {
                        window.push_notification(format!("Could not create file: {err}"), cx);
                        return false;
                    }
                    self.tabs[idx].file_path = Some(target.clone());
                    self.tabs[idx].pending_save_dir = None;
                    self.tabs[idx].custom_title = None;
                    self.tabs[idx].untitled_index = None;
                    self.tabs[idx].sync_markdown_mode(cx);
                    self.tabs[idx].mark_clean_on_disk();
                    self.tabs[idx].persisted_draft_hash = None;
                    self.session_store.remove_draft(tab_id);
                    self.expanded_dirs.insert(dir);
                    self.focused_vault_path = Some(target);
                    self.status_hint = Some(format!("Created {clean}").into());
                    self.refresh_vault_tree(cx);
                    self.persist_session_snapshot(cx);
                    cx.notify();
                    true
                }
                Err(err) => {
                    window.push_notification(format!("Invalid name: {err}"), cx);
                    false
                }
            }
        }
    }

    fn commit_header_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab_id) = self.editing_header_tab.take() else {
            return;
        };
        let Some(input) = self.header_rename_input.take() else {
            self._header_rename_sub = None;
            return;
        };
        self._header_rename_sub = None;

        let new_name = input.read(cx).value().to_string();
        self.apply_tab_rename(&tab_id, &new_name, window, cx);
        self.focus_active_editor(window, cx);
        cx.notify();
    }

    fn prompt_rename_tab(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.get(index) else {
            return;
        };
        let tab_id = tab.id.clone();
        let current_title = tab.display_title();
        let input = cx.new(|cx| {
            let mut s = InputState::new(window, cx);
            s.set_value(&current_title, window, cx);
            s.select_all(window, cx);
            s
        });
        let view = cx.entity().clone();

        let sub_id = tab_id.clone();
        let sub_input = input.clone();
        self._dialog_sub = Some(cx.subscribe_in(
            &input,
            window,
            move |this, _, ev: &InputEvent, window, cx| {
                if let InputEvent::PressEnter { .. } = ev {
                    let raw = sub_input.read(cx).value().to_string();
                    if this.apply_tab_rename(&sub_id, &raw, window, cx) {
                        this._dialog_sub = None;
                        window.close_dialog(cx);
                    }
                }
            },
        ));

        let input_focus = input.clone();
        window.defer(cx, move |window, cx| {
            input_focus.update(cx, |s, cx| s.focus(window, cx));
        });

        window.open_dialog(cx, move |dialog, window, cx| {
            let input_ok = input.clone();
            let view_ok = view.clone();
            let id_ok = tab_id.clone();

            dialog
                .title("Rename Tab")
                .w(px(380.))
                .rounded(cx.theme().radius_lg)
                .overflow_hidden()
                .entrance(DialogEntrance::Fade)
                .centered()
                .child(nice_input_box(&input, false, window, cx))
                .footer(
                    DialogFooter::new()
                        .child(
                            Button::new("cancel-tab-rn")
                                .ghost()
                                .cursor_pointer()
                                .label("Cancel")
                                .on_click(|_, window, cx| {
                                    window.close_dialog(cx);
                                }),
                        )
                        .child(
                            Button::new("confirm-tab-rn")
                                .primary()
                                .cursor_pointer()
                                .label("Rename")
                                .on_click(move |_, window, cx| {
                                    let raw = input_ok.read(cx).value().to_string();
                                    let ok = view_ok.update(cx, |this, cx| {
                                        this.apply_tab_rename(&id_ok, &raw, window, cx)
                                    });
                                    if ok {
                                        window.close_dialog(cx);
                                    }
                                }),
                        ),
                )
        });
    }

    // --- Vault Actions ---

    fn pick_vault_dir(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.file_dialog_open {
            return;
        }
        self.file_dialog_open = true;

        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Select Vault Folder".into()),
        });

        cx.spawn_in(window, async move |this: WeakEntity<Self>, cx| {
            let result = rx.await;
            let _ = this.update(cx, |this, cx| {
                this.file_dialog_open = false;
                if let Ok(Ok(Some(mut dirs))) = result
                    && let Some(dir) = dirs.pop()
                    && dir.is_dir()
                {
                    this.apply_vault_dir(dir, cx);
                }
            });
        })
        .detach();
    }

    fn pick_first_run_parent_dir(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.file_dialog_open {
            return;
        }
        self.file_dialog_open = true;

        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Choose Parent Folder for New Vault".into()),
        });

        cx.spawn_in(window, async move |this: WeakEntity<Self>, cx| {
            let result = rx.await;
            let _ = this.update(cx, |this, cx| {
                this.file_dialog_open = false;
                if let Ok(Ok(Some(mut dirs))) = result
                    && let Some(dir) = dirs.pop()
                    && dir.is_dir()
                {
                    this.first_run_vault_base = Some(dir);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn pick_first_run_existing_dir(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.file_dialog_open {
            return;
        }
        self.file_dialog_open = true;

        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Open Existing Vault Folder".into()),
        });

        cx.spawn_in(window, async move |this: WeakEntity<Self>, cx| {
            let result = rx.await;
            let _ = this.update(cx, |this, cx| {
                this.file_dialog_open = false;
                if let Ok(Ok(Some(mut dirs))) = result
                    && let Some(dir) = dirs.pop()
                    && dir.is_dir()
                {
                    this.first_run_existing_dir = Some(dir);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn apply_vault_dir(&mut self, dir: PathBuf, cx: &mut Context<Self>) {
        self.config.vault_dir = Some(dir.clone());
        if self.config.default_save_dir.is_none() {
            self.config.default_save_dir = Some(dir);
        }
        self.expanded_dirs.clear();
        self.focused_vault_path = None;
        self.cancel_sidebar_inline_edit();
        self.refresh_vault_tree(cx);
        let _ = self.config.save();
        cx.notify();
    }

    fn complete_first_run_setup(
        &mut self,
        dir: PathBuf,
        status: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.first_run_pending = false;
        self.first_run_vault_base = None;
        self.first_run_existing_dir = None;
        self._first_run_sub = None;
        self.apply_vault_dir(dir.clone(), cx);
        for tab in &mut self.tabs {
            if tab.file_path.is_none() {
                tab.pending_save_dir = Some(dir.clone());
            }
        }
        if self.tabs.is_empty() {
            self.create_implicit_untitled_tab(window, cx);
        }
        self.status_hint = Some(status.into());
        self.focus_active_editor(window, cx);
        cx.notify();
    }

    fn confirm_first_run_create(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let raw_name = self.first_run_input.read(cx).value().to_string();
        let base_dir = self
            .first_run_vault_base
            .clone()
            .unwrap_or_else(AppConfig::system_fallback_dir);
        match validate_entry_name(&raw_name) {
            Ok(clean) => {
                let target = base_dir.join(&clean);
                let existed = target.exists();
                if let Err(err) = fs::create_dir_all(&target) {
                    window.push_notification(format!("Could not create vault folder: {err}"), cx);
                    return;
                }
                let status = if existed {
                    format!("Using vault {clean}")
                } else {
                    format!("Created vault {clean}")
                };
                self.complete_first_run_setup(target, status, window, cx);
            }
            Err(err) => {
                window.push_notification(err.to_string(), cx);
            }
        }
    }

    fn render_minimal_titlebar(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let radii = window_corner_radii(window, cx);
        let controls_mode = titlebar_controls_mode(
            cfg!(target_os = "windows"),
            matches!(window.window_decorations(), Decorations::Client { .. }),
        );
        let view = cx.entity().clone();
        TitleBar::new()
            .h(px(46.))
            .window_controls(controls_mode == TitleBarControlsMode::BuiltIn)
            .rounded_tl(radii.top_left)
            .rounded_tr(radii.top_right)
            .child(
                h_flex()
                    .w_full()
                    .h_full()
                    .items_center()
                    .child(
                        div()
                            .id("minimal-tb-spacer")
                            .flex_1()
                            .h_full()
                            .on_click(|ev, window, _| {
                                if !cfg!(target_os = "windows") && ev.click_count() == 2 {
                                    window.zoom_window();
                                }
                            }),
                    )
                    .child(
                        h_flex()
                            .id("minimal-tb-right")
                            .h_full()
                            .gap_1()
                            .items_center()
                            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                cx.stop_propagation();
                            })
                            .on_click(|_, _, cx| {
                                cx.stop_propagation();
                            })
                            .child(
                                Button::new("minimal-tb-theme")
                                    .ghost()
                                    .small()
                                    .cursor_pointer()
                                    .icon(
                                        Icon::new(match self.config.theme {
                                            AppThemeMode::Dark => IconName::Sun,
                                            AppThemeMode::Light => IconName::Moon,
                                        })
                                        .size(px(16.)),
                                    )
                                    .tooltip("Toggle Dark / Light Theme")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.toggle_theme(window, cx);
                                    })),
                            )
                            .when(controls_mode == TitleBarControlsMode::CustomEdge, |this| {
                                let wc = window.window_controls();
                                let is_max = window.is_maximized();
                                let view_close = view.clone();
                                this.child(EdgeWindowControls::new(
                                    wc.minimize,
                                    wc.maximize,
                                    is_max,
                                    move |window, cx| {
                                        view_close.update(cx, |this, cx| {
                                            this.capture_window_state(window);
                                            this.flush_on_exit(cx);
                                        });
                                        window.remove_window();
                                    },
                                ))
                            })
                            .when(controls_mode != TitleBarControlsMode::CustomEdge, |this| {
                                this.pr_2()
                            }),
                    ),
            )
            .into_any_element()
    }

    fn render_welcome_screen(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let radii = window_corner_radii(window, cx);
        let theme = cx.theme().clone();
        let docs_dir = AppConfig::system_fallback_dir();
        let base_dir = self
            .first_run_vault_base
            .clone()
            .unwrap_or_else(|| docs_dir.clone());
        let entered = self.first_run_input.read(cx).value().trim().to_string();
        let create_preview = if entered.is_empty() {
            base_dir.display().to_string()
        } else {
            base_dir.join(&entered).display().to_string()
        };
        let docs_label = docs_dir.display().to_string();
        let existing_dir = self.first_run_existing_dir.clone();

        v_flex()
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .rounded_tl(radii.top_left)
            .rounded_tr(radii.top_right)
            .rounded_bl(radii.bottom_left)
            .rounded_br(radii.bottom_right)
            .overflow_hidden()
            .child(self.render_minimal_titlebar(window, cx))
            .child(
                v_flex()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .items_center()
                    .justify_center()
                    .px_6()
                    .pb_10()
                    .child(
                        v_flex()
                            .w(px(468.))
                            .max_w_full()
                            .gap_5()
                            // Brand Header
                            .child(
                                v_flex()
                                    .items_center()
                                    .gap_2()
                                    .child(img("icons/aksharam.png").size(px(56.)))
                                    .child(
                                        Label::new(format!("Welcome to {}", brand::APP_NAME))
                                            .text_xl()
                                            .font_semibold()
                                            .text_color(theme.foreground),
                                    )
                                    .child(
                                        Label::new("Choose where to keep your files and folders.")
                                            .text_sm()
                                            .text_color(theme.muted_foreground),
                                    ),
                            )
                            // Option 1: Create a new vault
                            .child(
                                v_flex()
                                    .p_4()
                                    .gap_3()
                                    .rounded(theme.radius_lg)
                                    .bg(theme.secondary.opacity(0.45))
                                    .border_1()
                                    .border_color(theme.border)
                                    .child(
                                        h_flex()
                                            .gap_2()
                                            .items_center()
                                            .child(
                                                Icon::from(LucideIcon::FolderPlus)
                                                    .size(px(16.))
                                                    .text_color(theme.foreground),
                                            )
                                            .child(
                                                Label::new("Create a new vault")
                                                    .text_sm()
                                                    .font_semibold()
                                                    .text_color(theme.foreground),
                                            ),
                                    )
                                    .child(nice_input_box(&self.first_run_input, false, window, cx))
                                    .child(
                                        h_flex()
                                            .gap_2()
                                            .items_center()
                                            .justify_between()
                                            .child(
                                                Label::new(format!("Location: {create_preview}"))
                                                    .text_xs()
                                                    .text_color(theme.muted_foreground)
                                                    .truncate(),
                                            )
                                            .child(
                                                Button::new("welcome-change-parent")
                                                    .ghost()
                                                    .xsmall()
                                                    .cursor_pointer()
                                                    .label("Change...")
                                                    .on_click(cx.listener(|this, _, window, cx| {
                                                        this.pick_first_run_parent_dir(window, cx);
                                                    })),
                                            ),
                                    )
                                    .child(
                                        h_flex().justify_end().child(
                                            Button::new("welcome-create-vault")
                                                .primary()
                                                .small()
                                                .cursor_pointer()
                                                .label("Create Vault")
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    this.confirm_first_run_create(window, cx);
                                                })),
                                        ),
                                    ),
                            )
                            // Option 2: Open an existing folder
                            .child(
                                v_flex()
                                    .p_4()
                                    .gap_3()
                                    .rounded(theme.radius_lg)
                                    .bg(theme.secondary.opacity(0.45))
                                    .border_1()
                                    .border_color(theme.border)
                                    .child(
                                        h_flex()
                                            .gap_2()
                                            .items_center()
                                            .child(
                                                Icon::new(IconName::FolderOpen)
                                                    .size(px(16.))
                                                    .text_color(theme.foreground),
                                            )
                                            .child(
                                                Label::new("Open an existing folder")
                                                    .text_sm()
                                                    .font_semibold()
                                                    .text_color(theme.foreground),
                                            ),
                                    )
                                    .when_none(&existing_dir, |card| {
                                        card.child(
                                            h_flex()
                                                .gap_3()
                                                .items_center()
                                                .justify_between()
                                                .child(
                                                    Label::new(
                                                        "Use a folder you already have on disk.",
                                                    )
                                                    .text_xs()
                                                    .text_color(theme.muted_foreground),
                                                )
                                                .child(
                                                    Button::new("welcome-open-choose")
                                                        .secondary()
                                                        .small()
                                                        .cursor_pointer()
                                                        .label("Choose Folder...")
                                                        .on_click(cx.listener(
                                                            |this, _, window, cx| {
                                                                this.pick_first_run_existing_dir(
                                                                    window, cx,
                                                                );
                                                            },
                                                        )),
                                                ),
                                        )
                                    })
                                    .when_some(existing_dir.clone(), |card, chosen| {
                                        let chosen_label = chosen.display().to_string();
                                        card.child(
                                            div()
                                                .w_full()
                                                .px_3()
                                                .py_2()
                                                .rounded(theme.radius)
                                                .bg(theme.background)
                                                .border_1()
                                                .border_color(theme.border)
                                                .child(
                                                    Label::new(chosen_label)
                                                        .text_xs()
                                                        .text_color(theme.foreground)
                                                        .truncate(),
                                                ),
                                        )
                                        .child(
                                            h_flex()
                                                .gap_2()
                                                .justify_end()
                                                .child(
                                                    Button::new("welcome-open-rechoose")
                                                        .secondary()
                                                        .small()
                                                        .cursor_pointer()
                                                        .label("Change...")
                                                        .on_click(cx.listener(
                                                            |this, _, window, cx| {
                                                                this.pick_first_run_existing_dir(
                                                                    window, cx,
                                                                );
                                                            },
                                                        )),
                                                )
                                                .child(
                                                    Button::new("welcome-open-confirm")
                                                        .primary()
                                                        .small()
                                                        .cursor_pointer()
                                                        .label("Open Vault")
                                                        .on_click(cx.listener(
                                                            move |this, _, window, cx| {
                                                                let label = chosen
                                                                    .file_name()
                                                                    .and_then(|n| n.to_str())
                                                                    .unwrap_or("folder")
                                                                    .to_string();
                                                                this.complete_first_run_setup(
                                                                    chosen.clone(),
                                                                    format!("Using vault {label}"),
                                                                    window,
                                                                    cx,
                                                                );
                                                            },
                                                        )),
                                                ),
                                        )
                                    }),
                            )
                            // Quiet skip action
                            .child(
                                v_flex()
                                    .items_center()
                                    .gap_1()
                                    .child(
                                        Button::new("welcome-skip")
                                            .ghost()
                                            .small()
                                            .cursor_pointer()
                                            .label("Skip (use Documents)")
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                let fallback = AppConfig::system_fallback_dir();
                                                this.complete_first_run_setup(
                                                    fallback,
                                                    "Using Documents as vault".to_string(),
                                                    window,
                                                    cx,
                                                );
                                            })),
                                    )
                                    .child(
                                        Label::new(docs_label)
                                            .text_xs()
                                            .text_color(theme.muted_foreground.opacity(0.8)),
                                    ),
                            ),
                    ),
            )
            .into_any_element()
    }

    fn cancel_sidebar_inline_edit(&mut self) {
        self.sidebar_inline_edit = None;
        self.sidebar_inline_input = None;
        self.sidebar_inline_initial.clear();
        self.sidebar_inline_focused = false;
        self._sidebar_inline_sub = None;
    }

    fn begin_sidebar_inline_edit(
        &mut self,
        edit: SidebarInlineEdit,
        initial_value: String,
        placeholder: &'static str,
        select_stem_is_dir: Option<bool>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.cancel_header_rename();
        if !self.sidebar_open {
            self.sidebar_open = true;
            self.sidebar_anim_epoch = self.sidebar_anim_epoch.wrapping_add(1);
        }

        let scroll_target = match &edit {
            SidebarInlineEdit::CreateFile { parent_dir }
            | SidebarInlineEdit::CreateFolder { parent_dir } => {
                if self.vault_search_open {
                    self.vault_search_open = false;
                    self.vault_search_input.update(cx, |s, cx| {
                        s.set_value("", window, cx);
                    });
                    self.vault_search_results.clear();
                }
                let is_dir = matches!(edit, SidebarInlineEdit::CreateFolder { .. });
                let root = self.config.active_vault_dir();
                if parent_dir != &root {
                    let deferred = expand_dir_sync_bounded(
                        &mut self.vault_entries,
                        &root,
                        parent_dir,
                        &mut self.expanded_dirs,
                        MAX_SYNC_EXPAND_ENTRIES,
                    );
                    if let Some(watcher) = self.vault_watcher.as_mut() {
                        watcher.sync_dirs(&root, &self.expanded_dirs);
                    }
                    if deferred {
                        self.refresh_vault_tree(cx);
                    }
                }
                inline_create_slot(&self.vault_entries, &root, Some((parent_dir, is_dir)))
                    .map(|s| s.row_index)
            }
            SidebarInlineEdit::Rename { path, .. } => {
                let entries = if self.vault_search_open
                    && !self.vault_search_input.read(cx).value().trim().is_empty()
                {
                    &self.vault_search_results
                } else {
                    &self.vault_entries
                };
                entries.iter().position(|e| &e.path == path)
            }
        };

        let init_for_input = initial_value.clone();
        let input = cx.new(|cx| {
            let mut s = InputState::new(window, cx).placeholder(placeholder);
            if !init_for_input.is_empty() {
                s.set_value(&init_for_input, window, cx);
                if let Some(is_dir) = select_stem_is_dir {
                    let end = rename_stem_selection_len(&init_for_input, is_dir);
                    s.set_selected_range(0..end, cx);
                } else {
                    s.select_all(window, cx);
                }
            }
            s
        });

        let sub = cx.subscribe_in(&input, window, |this, _, ev: &InputEvent, window, cx| {
            match ev {
                InputEvent::Focus => {
                    this.sidebar_inline_focused = true;
                }
                InputEvent::PressEnter { .. } => {
                    this.commit_sidebar_inline_edit(false, window, cx);
                }
                InputEvent::Blur => {
                    if this.sidebar_inline_focused {
                        this.commit_sidebar_inline_edit(true, window, cx);
                    }
                }
                _ => {}
            }
        });

        self.sidebar_inline_edit = Some(edit);
        self.sidebar_inline_initial = initial_value;
        self.sidebar_inline_focused = false;
        self.sidebar_inline_input = Some(input.clone());
        self._sidebar_inline_sub = Some(sub);

        if let Some(ix) = scroll_target {
            self.vault_scroll_handle
                .scroll_to_item(ix, ScrollStrategy::Nearest);
        }

        window.defer(cx, move |window, cx| {
            input.update(cx, |s, cx| s.focus(window, cx));
        });
        cx.notify();
    }

    fn begin_inline_create_file(
        &mut self,
        dir: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let untitled_index = self.next_untitled_index_for_dir(&dir);
        let default_name = format!("Untitled-{untitled_index}");
        self.begin_sidebar_inline_edit(
            SidebarInlineEdit::CreateFile { parent_dir: dir },
            default_name,
            "File name",
            None,
            window,
            cx,
        );
    }

    fn begin_inline_create_folder(
        &mut self,
        parent_dir: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.begin_sidebar_inline_edit(
            SidebarInlineEdit::CreateFolder { parent_dir },
            String::new(),
            "Folder name",
            None,
            window,
            cx,
        );
    }

    fn begin_inline_rename_vault_entry(
        &mut self,
        target_path: PathBuf,
        is_dir: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let current_name = target_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_string();
        self.begin_sidebar_inline_edit(
            SidebarInlineEdit::Rename {
                path: target_path,
                is_dir,
            },
            current_name,
            if is_dir { "Folder name" } else { "File name" },
            Some(is_dir),
            window,
            cx,
        );
    }

    fn commit_sidebar_inline_edit(
        &mut self,
        from_blur: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(edit) = self.sidebar_inline_edit.clone() else {
            return;
        };
        let Some(input) = self.sidebar_inline_input.clone() else {
            self.cancel_sidebar_inline_edit();
            return;
        };
        let raw = input.read(cx).value().to_string();
        let trimmed = raw.trim();
        let initial = self.sidebar_inline_initial.clone();

        if trimmed.is_empty() || (from_blur && trimmed == initial) {
            self.cancel_sidebar_inline_edit();
            cx.notify();
            return;
        }

        let result: Result<(), String> = match &edit {
            SidebarInlineEdit::CreateFile { parent_dir } => {
                match resolve_new_file_name(trimmed) {
                    Ok(clean) => {
                        let target = parent_dir.join(&clean);
                        if target.exists() {
                            Err(format!("\"{clean}\" already exists in this folder"))
                        } else if let Err(err) = fs::create_dir_all(parent_dir)
                            .map_err(anyhow::Error::from)
                            .and_then(|()| atomic_write(&target, b""))
                        {
                            Err(format!("Could not create file: {err}"))
                        } else {
                            self.expanded_dirs.insert(parent_dir.clone());
                            self.focused_vault_path = Some(target.clone());
                            let root = self.config.active_vault_dir();
                            insert_entry_sorted(
                                &mut self.vault_entries,
                                &root,
                                parent_dir,
                                target.clone(),
                                clean.clone(),
                                false,
                                false,
                            );
                            self.create_new_tab(
                                None,
                                Some(target),
                                None,
                                None,
                                "",
                                false,
                                window,
                                cx,
                            );
                            self.status_hint = Some(format!("Created {clean}").into());
                            self.refresh_vault_tree(cx);
                            self.persist_session_snapshot(cx);
                            Ok(())
                        }
                    }
                    Err(err) => Err(err.to_string()),
                }
            }
            SidebarInlineEdit::CreateFolder { parent_dir } => {
                match validate_entry_name(trimmed) {
                    Ok(clean) => {
                        let target = parent_dir.join(&clean);
                        if target.exists() {
                            Err(format!("\"{clean}\" already exists in this folder"))
                        } else if let Err(err) = fs::create_dir_all(&target) {
                            Err(format!("Failed to create folder: {err}"))
                        } else {
                            self.expanded_dirs.insert(parent_dir.clone());
                            self.expanded_dirs.insert(target.clone());
                            self.focused_vault_path = Some(target.clone());
                            let root = self.config.active_vault_dir();
                            insert_entry_sorted(
                                &mut self.vault_entries,
                                &root,
                                parent_dir,
                                target,
                                clean.clone(),
                                true,
                                true,
                            );
                            self.refresh_vault_tree(cx);
                            self.status_hint = Some(format!("Created folder {clean}").into());
                            Ok(())
                        }
                    }
                    Err(err) => Err(err.to_string()),
                }
            }
            SidebarInlineEdit::Rename { path, is_dir } => {
                if trimmed == initial {
                    Ok(())
                } else {
                    match rename_entry(path, trimmed) {
                        Ok(new_path) => {
                            self.retarget_paths_after_rename(path, &new_path, *is_dir, cx);
                            Ok(())
                        }
                        Err(err) => Err(err.to_string()),
                    }
                }
            }
        };

        match result {
            Ok(()) => {
                self.cancel_sidebar_inline_edit();
                if matches!(edit, SidebarInlineEdit::CreateFile { .. }) {
                    self.focus_active_editor(window, cx);
                }
                cx.notify();
            }
            Err(msg) => {
                window.push_notification(msg, cx);
                if from_blur {
                    self.cancel_sidebar_inline_edit();
                    cx.notify();
                } else {
                    window.defer(cx, move |window, cx| {
                        input.update(cx, |s, cx| s.focus(window, cx));
                    });
                }
            }
        }
    }

    fn render_sidebar_inline_input_row(
        &self,
        depth: usize,
        is_dir: bool,
        show_chevron_slot: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let Some(input) = self.sidebar_inline_input.clone() else {
            return div().h(px(32.)).w_full().into_any_element();
        };
        let indent = px(8.0 + (depth as f32) * 14.0);

        h_flex()
            .id("sidebar-inline-edit-row")
            .w_full()
            .h(px(32.))
            .pl(indent)
            .pr_2()
            .gap_2()
            .items_center()
            .rounded_md()
            .bg(theme.sidebar_accent.opacity(0.55))
            .on_click(|_, _, cx| {
                cx.stop_propagation();
            })
            .on_action(cx.listener(|this, _: &Escape, window, cx| {
                cx.stop_propagation();
                this.cancel_sidebar_inline_edit();
                this.focus_active_editor(window, cx);
                cx.notify();
            }))
            .when(show_chevron_slot && is_dir, |row| {
                row.child(div().w(px(14.)).flex_shrink_0())
            })
            .child(
                Icon::new(if is_dir {
                    IconName::Folder
                } else {
                    IconName::FileText
                })
                .size(px(15.))
                .text_color(theme.foreground),
            )
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .h(px(24.))
                    .px_1p5()
                    .items_center()
                    .rounded(px(4.))
                    .bg(theme.background)
                    .border_1()
                    .border_color(theme.primary.opacity(0.85))
                    .child(
                        Input::new(&input)
                            .small()
                            .appearance(false)
                            .bordered(false)
                            .focus_bordered(false),
                    ),
            )
            .into_any_element()
    }

    fn move_vault_entry(
        &mut self,
        src: &Path,
        dest_dir: &Path,
        is_dir: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if src == dest_dir || src.parent() == Some(dest_dir) {
            return;
        }
        match move_entry(src, dest_dir) {
            Ok(new_path) => {
                if new_path != src {
                    self.expanded_dirs.insert(dest_dir.to_path_buf());
                    self.retarget_paths_after_rename(src, &new_path, is_dir, cx);
                    let folder_name = dest_dir
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("folder");
                    self.status_hint = Some(format!("Moved to {folder_name}").into());
                    cx.notify();
                }
            }
            Err(err) => {
                window.push_notification(err.to_string(), cx);
            }
        }
    }

    fn retarget_paths_after_rename(
        &mut self,
        old_path: &Path,
        new_path: &Path,
        is_dir: bool,
        cx: &mut Context<Self>,
    ) {
        if is_dir {
            for tab in &mut self.tabs {
                if let Some(p) = &tab.file_path
                    && let Ok(rel) = p.strip_prefix(old_path)
                {
                    tab.file_path = Some(new_path.join(rel));
                    tab.sync_markdown_mode(cx);
                }
            }
            let updated_expanded: HashSet<PathBuf> = self
                .expanded_dirs
                .iter()
                .map(|p| {
                    if let Ok(rel) = p.strip_prefix(old_path) {
                        new_path.join(rel)
                    } else {
                        p.clone()
                    }
                })
                .collect();
            self.expanded_dirs = updated_expanded;
            if let Some(focused) = &self.focused_vault_path
                && let Ok(rel) = focused.strip_prefix(old_path)
            {
                self.focused_vault_path = Some(new_path.join(rel));
            }
        } else {
            for tab in &mut self.tabs {
                if tab.file_path.as_deref() == Some(old_path) {
                    tab.file_path = Some(new_path.to_path_buf());
                    tab.sync_markdown_mode(cx);
                }
            }
            if self.focused_vault_path.as_deref() == Some(old_path) {
                self.focused_vault_path = Some(new_path.to_path_buf());
            }
        }
        if old_path.parent() == new_path.parent() {
            retarget_entries_after_rename(&mut self.vault_entries, old_path, new_path, is_dir);
            retarget_entries_after_rename(
                &mut self.vault_search_results,
                old_path,
                new_path,
                is_dir,
            );
        }
        self.refresh_vault_tree(cx);
        self.persist_session_snapshot(cx);
        cx.notify();
    }

    fn prompt_delete_vault_entry(
        &mut self,
        target_path: PathBuf,
        is_dir: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let name = target_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("item")
            .to_string();
        let view = cx.entity().clone();

        window.open_dialog(cx, move |dialog, _, cx| {
            let path_del = target_path.clone();
            let view_del = view.clone();
            dialog
                .title(if is_dir { "Delete Folder" } else { "Delete File" })
                .w(px(400.))
                .rounded(cx.theme().radius_lg)
                .overflow_hidden()
                .entrance(DialogEntrance::Fade)
                .centered()
                .child(Label::new(if is_dir {
                    format!("Delete folder \"{name}\" and all files inside it?")
                } else {
                    format!("Delete \"{name}\" permanently from disk?")
                }))
                .footer(
                    DialogFooter::new()
                        .child(
                            Button::new("cancel-del")
                                .ghost()
                                .cursor_pointer()
                                .label("Cancel")
                                .on_click(|_, window, cx| {
                                    window.close_dialog(cx);
                                }),
                        )
                        .child(
                            Button::new("confirm-del")
                                .danger()
                                .cursor_pointer()
                                .label("Delete")
                                .on_click(move |_, window, cx| {
                                    let res = if is_dir {
                                        fs::remove_dir_all(&path_del)
                                    } else {
                                        fs::remove_file(&path_del)
                                    };
                                    match res {
                                        Ok(()) => {
                                            window.close_dialog(cx);
                                            view_del.update(cx, |this, cx| {
                                                let mut ix = 0;
                                                while ix < this.tabs.len() {
                                                    let matches = this.tabs[ix]
                                                        .file_path
                                                        .as_ref()
                                                        .is_some_and(|p| {
                                                            if is_dir {
                                                                p.starts_with(&path_del)
                                                            } else {
                                                                p == &path_del
                                                            }
                                                        });
                                                    if matches {
                                                        this.force_close_tab(ix, window, cx);
                                                    } else {
                                                        ix += 1;
                                                    }
                                                }
                                                this.refresh_vault_tree(cx);
                                                cx.notify();
                                            });
                                        }
                                        Err(err) => {
                                            window.push_notification(
                                                format!("Delete failed: {err}"),
                                                cx,
                                            );
                                        }
                                    }
                                }),
                        ),
                )
        });
    }

    // --- Toggles & Config ---

    fn try_open_markdown_link_at_cursor(&self, cx: &mut App) {
        let Some(tab) = self.active_tab() else {
            return;
        };
        if !tab.is_markdown() {
            return;
        }
        let state = tab.editor.read(cx);
        let pos = state.cursor_position();
        let line_idx = pos.line as usize;
        let col_chars = pos.character as usize;
        let text = state.text();
        if line_idx < text.len_lines(ropey::LineType::LF) {
            let line = text.line(line_idx, ropey::LineType::LF).to_string();
            if let Some(url) = url_at_position(line.trim_end_matches(['\r', '\n']), col_chars) {
                cx.open_url(&url);
            }
        }
    }

    fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        self.sidebar_open = !self.sidebar_open;
        self.sidebar_anim_epoch = self.sidebar_anim_epoch.wrapping_add(1);
        if self.sidebar_open {
            self.refresh_vault_tree(cx);
        }
        if self.session_store.is_enabled() {
            self.config.sidebar_open = self.sidebar_open;
            self.schedule_config_save(cx);
        }
        cx.notify();
    }

    fn toggle_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let next_preset = match self.config.theme {
            AppThemeMode::Dark => "editorial-light",
            AppThemeMode::Light => "charcoal-grey",
        };
        self.select_preset_theme(next_preset, window, cx);
    }

    fn select_preset_theme(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let preset = crate::themes::find_preset(id);
        self.config.theme = if preset.is_dark {
            AppThemeMode::Dark
        } else {
            AppThemeMode::Light
        };
        self.config.theme_id = Some(preset.id.to_string());
        self.config.active_custom_theme = None;
        apply_config_theme(&self.config, Some(self.cached_mono_font.clone()), window, cx);
        self.schedule_config_save(cx);
        cx.notify();
    }

    fn select_custom_theme(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(ct) = self.config.custom_themes.iter().find(|c| c.name == name) {
            self.config.theme = if ct.is_dark {
                AppThemeMode::Dark
            } else {
                AppThemeMode::Light
            };
            self.config.active_custom_theme = Some(name.to_string());
            apply_config_theme(&self.config, Some(self.cached_mono_font.clone()), window, cx);
            self.schedule_config_save(cx);
            cx.notify();
        }
    }

    fn set_custom_accent(
        &mut self,
        accent_hex: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.config.custom_accent = accent_hex;
        apply_config_theme(&self.config, Some(self.cached_mono_font.clone()), window, cx);
        self.schedule_config_save(cx);
        cx.notify();
    }

    fn set_animations_enabled(&mut self, enabled: bool, cx: &mut Context<Self>) {
        if self.config.animations_enabled != enabled {
            self.config.animations_enabled = enabled;
            apply_animations_preference(enabled, cx);
            self.schedule_config_save(cx);
            cx.notify();
        }
    }

    fn toggle_word_wrap(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.config.word_wrap = !self.config.word_wrap;
        for tab in &self.tabs {
            tab.apply_editor_config(&self.config, window, cx);
        }
        self.schedule_config_save(cx);
        cx.notify();
    }

    fn toggle_line_numbers(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.config.show_line_numbers = !self.config.show_line_numbers;
        for tab in &self.tabs {
            tab.apply_editor_config(&self.config, window, cx);
        }
        self.schedule_config_save(cx);
        cx.notify();
    }

    fn toggle_indent_guides(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.config.show_indent_guides = !self.config.show_indent_guides;
        for tab in &self.tabs {
            tab.apply_editor_config(&self.config, window, cx);
        }
        self.schedule_config_save(cx);
        cx.notify();
    }

    fn adjust_font_size(&mut self, delta: f32, cx: &mut Context<Self>) {
        self.config.font_size = (self.config.font_size + delta).clamp(12.0, 28.0);
        self.schedule_config_save(cx);
        cx.notify();
    }

    fn set_editor_horizontal_padding(&mut self, value: f32, persist: bool, cx: &mut Context<Self>) {
        let next = AppConfig::clamp_editor_horizontal_padding(value);
        let changed = (next - self.config.editor_horizontal_padding).abs() >= 0.5;
        if changed {
            self.config.editor_horizontal_padding = next;
        }
        if persist {
            self.schedule_config_save(cx);
        }
        if changed {
            cx.notify();
        }
    }

    fn pick_default_save_dir(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.file_dialog_open {
            return;
        }
        self.file_dialog_open = true;

        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Select Default Save Folder".into()),
        });

        cx.spawn_in(window, async move |this: WeakEntity<Self>, cx| {
            let result = rx.await;
            let _ = this.update(cx, |this, cx| {
                this.file_dialog_open = false;
                if let Ok(Ok(Some(mut dirs))) = result
                    && let Some(dir) = dirs.pop()
                    && dir.is_dir()
                {
                    this.config.default_save_dir = Some(dir);
                    this.refresh_vault_tree(cx);
                    this.schedule_config_save(cx);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn update_shortcut(
        &mut self,
        action: ShortcutAction,
        binding: String,
        cx: &mut Context<Self>,
    ) -> bool {
        if !validate_keystroke_string(&binding, cx, action_for_shortcut(action)) {
            return false;
        }
        self.config.shortcuts.set(action, binding);
        apply_keybindings(&self.config.shortcuts, cx, action_for_shortcut);
        self.schedule_config_save(cx);
        cx.notify();
        true
    }

    fn reset_all_shortcuts(&mut self, cx: &mut Context<Self>) {
        self.config.shortcuts.reset_all();
        apply_keybindings(&self.config.shortcuts, cx, action_for_shortcut);
        self.schedule_config_save(cx);
        cx.notify();
    }

    fn open_settings_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_settings_dialog_section(SettingsSection::Appearance, window, cx);
    }

    fn open_settings_dialog_section(
        &mut self,
        initial_section: SettingsSection,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let app_entity = cx.entity().clone();
        let cfg = self.config.clone();
        let settings_view =
            cx.new(|cx| SettingsView::new(app_entity, cfg, initial_section, window, cx));
        window.open_dialog(cx, move |dialog, _, cx| {
            dialog
                .p_0()
                .close_button(false)
                .w(px(880.))
                .max_w(px(880.))
                .rounded(cx.theme().radius_lg)
                .overflow_hidden()
                .entrance(DialogEntrance::Fade)
                .centered()
                .content({
                    let settings_view = settings_view.clone();
                    move |content, _, _| content.p_0().gap_0().child(settings_view.clone())
                })
        });
    }

    fn render_sidebar(
        &self,
        bottom_left_radius: Pixels,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let vault_root = self.config.active_vault_dir();
        let vault_label = vault_root
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("Vault")
            .to_string();
        let active_file_path = self.active_tab().and_then(|t| t.file_path.clone());
        let animations_on = self.config.animations_enabled;
        let view_ctx = cx.entity().clone();

        let sidebar = v_flex()
            .relative()
            .w(px(248.))
            .flex_shrink_0()
            .h_full()
            .bg(theme.sidebar)
            .rounded_bl(bottom_left_radius)
            .border_r_1()
            .border_color(theme.sidebar_border)
            .text_color(theme.sidebar_foreground)
            .child(
                h_flex()
                    .h(px(40.))
                    .px_3()
                    .border_b_1()
                    .border_color(theme.sidebar_border)
                    .items_center()
                    .justify_between()
                    .child(
                        h_flex()
                            .id("vault-switcher")
                            .gap_2()
                            .items_center()
                            .min_w_0()
                            .flex_1()
                            .px_1p5()
                            .py_1()
                            .rounded_md()
                            .cursor_pointer()
                            .hover(|s| s.bg(theme.sidebar_accent))
                            .drag_over::<DraggedVaultEntry>(|style, _, _, cx| {
                                style
                                    .bg(cx.theme().sidebar_accent)
                                    .border_1()
                                    .border_color(cx.theme().primary)
                            })
                            .on_drop(cx.listener(|this, dragged: &DraggedVaultEntry, window, cx| {
                                cx.stop_propagation();
                                let root = this.config.active_vault_dir();
                                this.move_vault_entry(
                                    &dragged.path,
                                    &root,
                                    dragged.is_dir,
                                    window,
                                    cx,
                                );
                            }))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.pick_vault_dir(window, cx);
                            }))
                            .child(
                                Icon::new(IconName::FolderOpen)
                                    .size(px(16.))
                                    .text_color(theme.muted_foreground),
                            )
                            .child(
                                Label::new(vault_label)
                                    .text_sm()
                                    .font_semibold()
                                    .text_color(theme.sidebar_foreground)
                                    .truncate(),
                            ),
                    )
                    .child(
                        h_flex()
                            .gap_0p5()
                            .items_center()
                            .child(
                                Button::new("vault-new-untitled")
                                    .ghost()
                                    .small()
                                    .cursor_pointer()
                                    .icon(Icon::from(LucideIcon::FilePlus).size(px(16.)))
                                    .tooltip("New Untitled")
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        let dir = this.current_vault_target_dir();
                                        this.begin_inline_create_file(dir, window, cx);
                                    })),
                            )
                            .child(
                                Button::new("vault-new-folder")
                                    .ghost()
                                    .small()
                                    .cursor_pointer()
                                    .icon(Icon::from(LucideIcon::FolderPlus).size(px(16.)))
                                    .tooltip("New Folder")
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        let dir = this.current_vault_target_dir();
                                        this.begin_inline_create_folder(dir, window, cx);
                                    })),
                            )
                            .child(
                                Button::new("vault-search")
                                    .ghost()
                                    .small()
                                    .selected(self.vault_search_open)
                                    .cursor_pointer()
                                    .icon(Icon::new(IconName::Search).size(px(15.)))
                                    .tooltip("Find Files & Folders in Vault")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.vault_search_open = !this.vault_search_open;
                                        if this.vault_search_open {
                                            let search_input = this.vault_search_input.clone();
                                            window.defer(cx, move |window, cx| {
                                                search_input.update(cx, |s, cx| s.focus(window, cx));
                                            });
                                            this.schedule_vault_search(cx);
                                        } else {
                                            this.vault_search_input.update(cx, |s, cx| {
                                                s.set_value("", window, cx);
                                            });
                                            this.vault_search_results.clear();
                                        }
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
            .when(self.vault_search_open, |this| {
                this.child(
                    h_flex()
                        .px_2p5()
                        .pt_2()
                        .pb_1()
                        .gap_1()
                        .items_center()
                        .on_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                            if ev.keystroke.key == "escape" {
                                cx.stop_propagation();
                                this.vault_search_open = false;
                                this.vault_search_input.update(cx, |s, cx| {
                                    s.set_value("", window, cx);
                                });
                                this.vault_search_results.clear();
                                this.focus_active_editor(window, cx);
                                cx.notify();
                            }
                        }))
                        .child(
                            nice_input_box(&self.vault_search_input, true, window, cx)
                                .flex_1()
                                .min_w_0(),
                        )
                        .when(!self.vault_search_input.read(cx).value().is_empty(), |row| {
                            row.child(
                                Button::new("vault-search-clear")
                                    .ghost()
                                    .xsmall()
                                    .cursor_pointer()
                                    .icon(Icon::new(IconName::Close).size(px(13.)))
                                    .tooltip("Clear Search")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.vault_search_input.update(cx, |s, cx| {
                                            s.set_value("", window, cx);
                                            s.focus(window, cx);
                                        });
                                        this.vault_search_results.clear();
                                        cx.notify();
                                    })),
                            )
                        }),
                )
            })
            .child({
                let search_query = self.vault_search_input.read(cx).value().trim().to_string();
                let search_active = self.vault_search_open && !search_query.is_empty();
                let inline_create_spec = match &self.sidebar_inline_edit {
                    Some(SidebarInlineEdit::CreateFile { parent_dir }) if !search_active => {
                        Some((parent_dir.as_path(), false))
                    }
                    Some(SidebarInlineEdit::CreateFolder { parent_dir }) if !search_active => {
                        Some((parent_dir.as_path(), true))
                    }
                    _ => None,
                };
                let has_inline_create = inline_create_spec.is_some();
                let list_len = if search_active {
                    self.vault_search_results.len()
                } else {
                    self.vault_entries.len() + usize::from(has_inline_create)
                };
                let view_menu_bg = view_ctx.clone();
                let root_menu_bg = vault_root.clone();

                div()
                    .id("vault-scroll-area")
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .px_2()
                    .pt_2()
                    .on_click(cx.listener(|this, _, _, cx| {
                        if this.focused_vault_path.take().is_some() {
                            cx.notify();
                        }
                    }))
                    .drag_over::<DraggedVaultEntry>(|style, _, _, cx| {
                        style.bg(cx.theme().sidebar_accent.opacity(0.35))
                    })
                    .on_drop(cx.listener(|this, dragged: &DraggedVaultEntry, window, cx| {
                        cx.stop_propagation();
                        let root = this.config.active_vault_dir();
                        this.move_vault_entry(
                            &dragged.path,
                            &root,
                            dragged.is_dir,
                            window,
                            cx,
                        );
                    }))
                    .context_menu(move |menu, _, _| {
                        let v1 = view_menu_bg.clone();
                        let v2 = view_menu_bg.clone();
                        let r1 = root_menu_bg.clone();
                        let r2 = root_menu_bg.clone();
                        menu.item(PopupMenuItem::new("New Untitled").on_click(
                            move |_, window, cx| {
                                v1.update(cx, |this, cx| {
                                    this.begin_inline_create_file(r1.clone(), window, cx);
                                });
                            },
                        ))
                        .item(PopupMenuItem::new("New Folder").on_click(
                            move |_, window, cx| {
                                v2.update(cx, |this, cx| {
                                    this.begin_inline_create_folder(r2.clone(), window, cx);
                                });
                            },
                        ))
                    })
                    .when(self.vault_loading && !search_active && list_len == 0, |this| {
                        this.child(
                            div().px_3().py_4().child(
                                Label::new("Loading vault...")
                                    .text_xs()
                                    .text_color(theme.muted_foreground),
                            ),
                        )
                    })
                    .when(!self.vault_loading && search_active && list_len == 0, |this| {
                        this.child(
                            div().px_3().py_4().child(
                                Label::new("No matching files or folders.")
                                    .text_xs()
                                    .text_color(theme.muted_foreground),
                            ),
                        )
                    })
                    .when(!self.vault_loading && !search_active && list_len == 0, |this| {
                        this.child(
                            v_flex()
                                .gap_2()
                                .px_3()
                                .py_4()
                                .child(
                                    Label::new("This vault folder is empty.")
                                        .text_xs()
                                        .text_color(theme.muted_foreground),
                                )
                                .child(
                                    Button::new("empty-new-untitled")
                                        .small()
                                        .secondary()
                                        .cursor_pointer()
                                        .icon(
                                            Icon::from(LucideIcon::FilePlus).size(px(15.)),
                                        )
                                        .label("New Untitled")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            let dir = this.config.active_vault_dir();
                                            this.begin_inline_create_file(dir, window, cx);
                                        })),
                                ),
                        )
                    })
                    .when(list_len > 0, |this| {
                        let vault_root_list = vault_root.clone();
                        let active_file_list = active_file_path.clone();
                        let view_list = view_ctx.clone();
                        let total_rows = list_len + 2;

                        this.child(
                            div()
                                .relative()
                                .size_full()
                                .child(
                                    uniform_list(
                                        "vault-tree-list",
                                        total_rows,
                                        cx.processor(move |this, range: std::ops::Range<usize>, _window, cx| {
                                            let entries = if this.vault_search_open
                                                && !this
                                                    .vault_search_input
                                                    .read(cx)
                                                    .value()
                                                    .trim()
                                                    .is_empty()
                                            {
                                                &this.vault_search_results
                                            } else {
                                                &this.vault_entries
                                            };
                                            let inline_create = match &this.sidebar_inline_edit {
                                                Some(SidebarInlineEdit::CreateFile { parent_dir })
                                                    if !search_active =>
                                                {
                                                    Some((parent_dir.as_path(), false))
                                                }
                                                Some(SidebarInlineEdit::CreateFolder {
                                                    parent_dir,
                                                }) if !search_active => {
                                                    Some((parent_dir.as_path(), true))
                                                }
                                                _ => None,
                                            };
                                            let inline_slot = inline_create_slot(
                                                entries,
                                                &vault_root_list,
                                                inline_create,
                                            );
                                            let mut items = Vec::with_capacity(range.len());
                                            for row_ix in range {
                                                let Some(row) = sidebar_row_at(
                                                    entries.len(),
                                                    inline_slot,
                                                    row_ix,
                                                ) else {
                                                    items.push(
                                                        div().h(px(32.)).w_full().into_any_element(),
                                                    );
                                                    continue;
                                                };
                                                let ix = match row {
                                                    SidebarTreeRow::InlineCreate {
                                                        depth,
                                                        is_dir,
                                                    } => {
                                                        items.push(
                                                            this.render_sidebar_inline_input_row(
                                                                depth, is_dir, false, cx,
                                                            ),
                                                        );
                                                        continue;
                                                    }
                                                    SidebarTreeRow::Entry(entry_ix) => entry_ix,
                                                };
                                                let entry = &entries[ix];
                                                let path = entry.path.clone();
                                                let is_dir = entry.is_dir;
                                                let is_renaming_this = matches!(
                                                    &this.sidebar_inline_edit,
                                                    Some(SidebarInlineEdit::Rename { path: p, .. })
                                                        if p == &path
                                                );
                                                if is_renaming_this {
                                                    let depth = if entry.parent_hint.is_some() {
                                                        0
                                                    } else {
                                                        entry.depth
                                                    };
                                                    items.push(
                                                        this.render_sidebar_inline_input_row(
                                                            depth, is_dir, true, cx,
                                                        ),
                                                    );
                                                    continue;
                                                }
                                                let theme = cx.theme();
                                                let expanded = entry.expanded;
                                                let is_search_hit = entry.parent_hint.is_some();
                                                let indent = if is_search_hit {
                                                    px(8.0)
                                                } else {
                                                    px(8.0 + (entry.depth as f32) * 14.0)
                                                };
                                                let is_active = !is_dir
                                                    && active_file_list
                                                        .as_ref()
                                                        .is_some_and(|p| p == &path);
                                                let is_focused_dir = is_dir
                                                    && this
                                                        .focused_vault_path
                                                        .as_ref()
                                                        .is_some_and(|p| p == &path);
                                                let view_menu = view_list.clone();
                                                let path_menu = path.clone();
                                                let parent_for_menu = if is_dir {
                                                    path.clone()
                                                } else {
                                                    path.parent()
                                                        .unwrap_or(&vault_root_list)
                                                        .to_path_buf()
                                                };
                                                let drop_dir = if is_dir {
                                                    path.clone()
                                                } else {
                                                    path.parent()
                                                        .unwrap_or(&vault_root_list)
                                                        .to_path_buf()
                                                };
                                                let display_name = display_entry_name(
                                                    &entry.name,
                                                    is_dir,
                                                    this.config.show_file_extensions,
                                                );
                                                let drag_entry = DraggedVaultEntry {
                                                    path: path.clone(),
                                                    name: display_name.clone(),
                                                    is_dir,
                                                };

                                                items.push(
                                                    h_flex()
                                                        .id(("vault-entry", ix))
                                                        .w_full()
                                                        .h(px(32.))
                                                        .pl(indent)
                                                        .pr_2()
                                                        .gap_2()
                                                        .items_center()
                                                        .rounded_md()
                                                        .cursor_pointer()
                                                        .on_drag(drag_entry, |drag, _, _, cx| {
                                                            cx.new(|_| drag.clone())
                                                        })
                                                        .drag_over::<DraggedVaultEntry>(
                                                            move |style, _, _, cx| {
                                                                if is_dir {
                                                                    style
                                                                        .bg(cx.theme().sidebar_accent)
                                                                        .border_1()
                                                                        .border_color(cx.theme().primary)
                                                                } else {
                                                                    style.bg(
                                                                        cx.theme()
                                                                            .sidebar_accent
                                                                            .opacity(0.45),
                                                                    )
                                                                }
                                                            },
                                                        )
                                                        .on_drop(cx.listener(
                                                            move |this,
                                                                  dragged: &DraggedVaultEntry,
                                                                  window,
                                                                  cx| {
                                                                cx.stop_propagation();
                                                                this.move_vault_entry(
                                                                    &dragged.path,
                                                                    &drop_dir,
                                                                    dragged.is_dir,
                                                                    window,
                                                                    cx,
                                                                );
                                                            },
                                                        ))
                                                        .when(is_active, |this| {
                                                            this.bg(theme.sidebar_accent)
                                                                .text_color(
                                                                    theme.sidebar_accent_foreground,
                                                                )
                                                                .font_medium()
                                                        })
                                                        .when(is_focused_dir, |this| {
                                                            this.bg(
                                                                theme.sidebar_accent.opacity(0.45),
                                                            )
                                                            .text_color(
                                                                theme.sidebar_accent_foreground,
                                                            )
                                                        })
                                                        .when(!is_active && !is_focused_dir, |this| {
                                                            this.hover(|s| {
                                                                s.bg(theme.sidebar_accent.opacity(0.65))
                                                            })
                                                        })
                                                        .on_click(cx.listener(
                                                            move |this, _, window, cx| {
                                                                cx.stop_propagation();
                                                                this.focused_vault_path =
                                                                    Some(path.clone());
                                                                if is_dir {
                                                                    if this.vault_search_open {
                                                                        this.reveal_vault_dir(&path, cx);
                                                                        this.vault_search_open = false;
                                                                    } else {
                                                                        if !this
                                                                            .expanded_dirs
                                                                            .remove(&path)
                                                                        {
                                                                            this.expanded_dirs
                                                                                .insert(path.clone());
                                                                        }
                                                                        this.refresh_vault_tree(cx);
                                                                    }
                                                                    cx.notify();
                                                                } else {
                                                                    this.open_path(
                                                                        path.clone(),
                                                                        window,
                                                                        cx,
                                                                    );
                                                                }
                                                            },
                                                        ))
                                                        .context_menu(move |menu, _, _| {
                                                            let v1 = view_menu.clone();
                                                            let v2 = view_menu.clone();
                                                            let v3 = view_menu.clone();
                                                            let v4 = view_menu.clone();
                                                            let v5 = view_menu.clone();
                                                            let pm1 = parent_for_menu.clone();
                                                            let pm2 = parent_for_menu.clone();
                                                            let p_self_open = path_menu.clone();
                                                            let p_self_ren = path_menu.clone();
                                                            let p_self_del = path_menu.clone();

                                                            if is_dir {
                                                                menu.item(
                                                                    PopupMenuItem::new(
                                                                        "New Untitled Here",
                                                                    )
                                                                    .on_click(move |_, window, cx| {
                                                                        v1.update(cx, |this, cx| {
                                                                            this.begin_inline_create_file(
                                                                                pm1.clone(),
                                                                                window,
                                                                                cx,
                                                                            );
                                                                        });
                                                                    }),
                                                                )
                                                                .item(
                                                                    PopupMenuItem::new(
                                                                        "New Subfolder",
                                                                    )
                                                                    .on_click(move |_, window, cx| {
                                                                        v2.update(cx, |this, cx| {
                                                                            this.begin_inline_create_folder(
                                                                                pm2.clone(),
                                                                                window,
                                                                                cx,
                                                                            );
                                                                        });
                                                                    }),
                                                                )
                                                                .separator()
                                                                .item(
                                                                    PopupMenuItem::new("Rename")
                                                                        .on_click(move |_, window, cx| {
                                                                            v3.update(cx, |this, cx| {
                                                                                this.begin_inline_rename_vault_entry(
                                                                                    p_self_ren.clone(),
                                                                                    true,
                                                                                    window,
                                                                                    cx,
                                                                                );
                                                                            });
                                                                        }),
                                                                )
                                                                .item(
                                                                    PopupMenuItem::new("Delete")
                                                                        .on_click(move |_, window, cx| {
                                                                            v4.update(cx, |this, cx| {
                                                                                this.prompt_delete_vault_entry(
                                                                                    p_self_del.clone(),
                                                                                    true,
                                                                                    window,
                                                                                    cx,
                                                                                );
                                                                            });
                                                                        }),
                                                                )
                                                            } else {
                                                                menu.item(
                                                                    PopupMenuItem::new("Open")
                                                                        .on_click(move |_, window, cx| {
                                                                            v1.update(cx, |this, cx| {
                                                                                this.open_path(
                                                                                    p_self_open.clone(),
                                                                                    window,
                                                                                    cx,
                                                                                );
                                                                            });
                                                                        }),
                                                                )
                                                                .separator()
                                                                .item(
                                                                    PopupMenuItem::new("New Untitled")
                                                                        .on_click(move |_, window, cx| {
                                                                            v2.update(cx, |this, cx| {
                                                                                this.begin_inline_create_file(
                                                                                    pm1.clone(),
                                                                                    window,
                                                                                    cx,
                                                                                );
                                                                            });
                                                                        }),
                                                                )
                                                                .item(
                                                                    PopupMenuItem::new(
                                                                        "New Folder",
                                                                    )
                                                                    .on_click(move |_, window, cx| {
                                                                        v5.update(cx, |this, cx| {
                                                                            this.begin_inline_create_folder(
                                                                                pm2.clone(),
                                                                                window,
                                                                                cx,
                                                                            );
                                                                        });
                                                                    }),
                                                                )
                                                                .separator()
                                                                .item(
                                                                    PopupMenuItem::new("Rename")
                                                                        .on_click(move |_, window, cx| {
                                                                            v3.update(cx, |this, cx| {
                                                                                this.begin_inline_rename_vault_entry(
                                                                                    p_self_ren.clone(),
                                                                                    false,
                                                                                    window,
                                                                                    cx,
                                                                                );
                                                                            });
                                                                        }),
                                                                )
                                                                .item(
                                                                    PopupMenuItem::new("Delete")
                                                                        .on_click(move |_, window, cx| {
                                                                            v4.update(cx, |this, cx| {
                                                                                this.prompt_delete_vault_entry(
                                                                                    p_self_del.clone(),
                                                                                    false,
                                                                                    window,
                                                                                    cx,
                                                                                );
                                                                            });
                                                                        }),
                                                                )
                                                            }
                                                        })
                                                        .when(is_dir, |this| {
                                                            this.child(
                                                                Icon::new(if expanded {
                                                                    IconName::ChevronDown
                                                                } else {
                                                                    IconName::ChevronRight
                                                                })
                                                                .size(px(14.))
                                                                .text_color(theme.muted_foreground),
                                                            )
                                                            .child(
                                                                Icon::new(if expanded {
                                                                    IconName::FolderOpen
                                                                } else {
                                                                    IconName::Folder
                                                                })
                                                                .size(px(15.))
                                                                .text_color(theme.muted_foreground),
                                                            )
                                                        })
                                                        .when(!is_dir, |this| {
                                                            this.child(
                                                                Icon::new(IconName::FileText)
                                                                    .size(px(15.))
                                                                    .text_color(if is_active {
                                                                        theme.foreground
                                                                    } else {
                                                                        theme.muted_foreground
                                                                    }),
                                                            )
                                                        })
                                                        .child(
                                                            h_flex()
                                                                .flex_1()
                                                                .min_w_0()
                                                                .gap_1p5()
                                                                .items_center()
                                                                .justify_between()
                                                                .child(
                                                                    Label::new(display_name)
                                                                        .text_sm()
                                                                        .text_color(if is_active || is_dir {
                                                                            theme.foreground
                                                                        } else {
                                                                            theme.sidebar_foreground
                                                                        })
                                                                        .truncate(),
                                                                )
                                                                .when_some(
                                                                    entry.parent_hint.clone(),
                                                                    |row, hint| {
                                                                        row.child(
                                                                            Label::new(hint)
                                                                                .text_xs()
                                                                                .text_color(
                                                                                    theme.muted_foreground,
                                                                                )
                                                                                .truncate(),
                                                                        )
                                                                    },
                                                                ),
                                                        )
                                                        .into_any_element(),
                                                );
                                            }
                                            items
                                        }),
                                    )
                                    .track_scroll(&self.vault_scroll_handle)
                                    .size_full(),
                                )
                                .child(
                                    EdgeScrollbar::vertical(
                                        "vault-edge-scrollbar",
                                        self.vault_scroll_handle.clone(),
                                    )
                                    .bottom_inset(px(56.)),
                                ),
                        )
                    })
            })
            // Soft gradient fade + pinned Settings footer
            .child(
                v_flex()
                    .occlude()
                    .absolute()
                    .bottom_0()
                    .left_0()
                    .right_0()
                    .rounded_bl(bottom_left_radius)
                    .child(
                        div().h(px(28.)).w_full().bg(linear_gradient(
                            180.,
                            linear_color_stop(theme.sidebar.opacity(0.0), 0.0),
                            linear_color_stop(theme.sidebar, 1.0),
                        )),
                    )
                    .child(
                        div()
                            .bg(theme.sidebar)
                            .rounded_bl(bottom_left_radius)
                            .px_2()
                            .pb_2()
                            .child(
                            h_flex()
                                .id("sb-settings")
                                .w_full()
                                .h(px(36.))
                                .px_2p5()
                                .gap_2p5()
                                .items_center()
                                .rounded_md()
                                .cursor_pointer()
                                .hover(|s| s.bg(theme.sidebar_accent))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.open_settings_dialog(window, cx);
                                }))
                                .child(
                                    Icon::new(IconName::Settings)
                                        .size(px(16.))
                                        .text_color(theme.muted_foreground),
                                )
                                .child(Label::new("Settings").text_sm().font_medium()),
                        ),
                    ),
            );

        let inner = sidebar;
        let outer = div()
            .h_full()
            .flex_shrink_0()
            .overflow_hidden()
            .rounded_bl(bottom_left_radius);

        if animations_on && self.sidebar_anim_epoch > 0 {
            let opening = self.sidebar_open;
            outer
                .child(inner)
                .with_animation(
                    ("sidebar-slide", self.sidebar_anim_epoch),
                    Animation::new(Duration::from_millis(220)).with_easing(ease_in_out_cubic),
                    move |this, delta| {
                        let t = if opening { delta } else { 1.0 - delta };
                        this.w(px(248. * t)).opacity(t)
                    },
                )
                .into_any_element()
        } else if self.sidebar_open {
            outer.w(px(248.)).child(inner).into_any_element()
        } else {
            div().w(px(0.)).h_full().into_any_element()
        }
    }
}

fn apply_animations_preference(enabled: bool, cx: &mut App) {
    let pref = if enabled {
        ReduceMotionPreference::Allow
    } else {
        ReduceMotionPreference::Reduce
    };
    set_reduce_motion_preference(pref, cx);
}

fn apply_config_theme(
    config: &AppConfig,
    mono_font_override: Option<SharedString>,
    window: &mut Window,
    cx: &mut App,
) {
    let custom = config
        .active_custom_theme
        .as_deref()
        .and_then(|name| config.custom_themes.iter().find(|c| c.name == name));
    let palette = resolve_palette(
        config.effective_preset_id(),
        config.custom_accent.as_deref(),
        custom,
    );
    apply_resolved_theme(&palette, mono_font_override, window, cx);
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SettingsSection {
    Appearance,
    Themes,
    VaultFiles,
    SavingStatus,
    Shortcuts,
    About,
}

struct SettingsView {
    app: Entity<AksharamApp>,
    section: SettingsSection,
    section_anim_epoch: u64,
    padding_slider: Entity<SliderState>,
    accent_input: Entity<InputState>,
    // Custom Theme Builder inputs
    ct_name: Entity<InputState>,
    ct_bg: Entity<InputState>,
    ct_sidebar: Entity<InputState>,
    ct_surface: Entity<InputState>,
    ct_border: Entity<InputState>,
    ct_fg: Entity<InputState>,
    ct_muted: Entity<InputState>,
    ct_accent: Entity<InputState>,
    // Shared custom color picker popover state (1 active picker, 3 sliders total)
    open_color_picker: Option<ColorFieldId>,
    cp_hue: Entity<SliderState>,
    cp_sat: Entity<SliderState>,
    cp_light: Entity<SliderState>,
    ct_is_dark: bool,
    // Shortcut recording state
    recording_shortcut: Option<ShortcutAction>,
    shortcut_focus: FocusHandle,
    _swatch_subs: Vec<Subscription>,
    _observe: Subscription,
}

impl SettingsView {
    fn new(
        app: Entity<AksharamApp>,
        cfg: AppConfig,
        initial_section: SettingsSection,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let padding_slider = cx.new(|_| {
            SliderState::new()
                .min(AppConfig::MIN_EDITOR_HORIZONTAL_PADDING)
                .max(AppConfig::MAX_EDITOR_HORIZONTAL_PADDING)
                .step(2.0)
                .default_value(cfg.clamped_editor_horizontal_padding())
        });
        let accent_input = cx.new(|cx| {
            let mut s = InputState::new(window, cx).placeholder("#2563EB");
            if let Some(hex) = &cfg.custom_accent {
                s.set_value(hex, window, cx);
            }
            s
        });
        let defaults = CustomTheme::default();
        let ct_name = cx.new(|cx| {
            let mut s = InputState::new(window, cx).placeholder("Theme name");
            s.set_value(&defaults.name, window, cx);
            s
        });
        let ct_bg = cx.new(|cx| {
            let mut s = InputState::new(window, cx);
            s.set_value(&defaults.background, window, cx);
            s
        });
        let ct_sidebar = cx.new(|cx| {
            let mut s = InputState::new(window, cx);
            s.set_value(&defaults.sidebar, window, cx);
            s
        });
        let ct_surface = cx.new(|cx| {
            let mut s = InputState::new(window, cx);
            s.set_value(&defaults.surface, window, cx);
            s
        });
        let ct_border = cx.new(|cx| {
            let mut s = InputState::new(window, cx);
            s.set_value(&defaults.border, window, cx);
            s
        });
        let ct_fg = cx.new(|cx| {
            let mut s = InputState::new(window, cx);
            s.set_value(&defaults.foreground, window, cx);
            s
        });
        let ct_muted = cx.new(|cx| {
            let mut s = InputState::new(window, cx);
            s.set_value(&defaults.muted_foreground, window, cx);
            s
        });
        let ct_accent = cx.new(|cx| {
            let mut s = InputState::new(window, cx);
            s.set_value(&defaults.accent, window, cx);
            s
        });
        let cp_hue = cx.new(|_| SliderState::new().min(0.0).max(360.0).step(1.0).default_value(220.0));
        let cp_sat = cx.new(|_| SliderState::new().min(0.0).max(100.0).step(1.0).default_value(80.0));
        let cp_light = cx.new(|_| SliderState::new().min(0.0).max(100.0).step(1.0).default_value(50.0));

        let _observe = cx.observe(&app, |_, _, cx| cx.notify());
        let mut swatch_subs = Vec::new();
        {
            let app_slider = app.clone();
            swatch_subs.push(cx.subscribe(&padding_slider, move |_, _, ev: &SliderEvent, cx| {
                match ev {
                    SliderEvent::Change(SliderValue::Single(value)) => {
                        app_slider.update(cx, |this, cx| {
                            this.set_editor_horizontal_padding(*value, false, cx);
                        });
                    }
                    SliderEvent::Release(SliderValue::Single(value)) => {
                        app_slider.update(cx, |this, cx| {
                            this.set_editor_horizontal_padding(*value, true, cx);
                        });
                    }
                    _ => {}
                }
            }));
        }
        for inp in [
            &accent_input,
            &ct_bg,
            &ct_sidebar,
            &ct_surface,
            &ct_border,
            &ct_fg,
            &ct_muted,
            &ct_accent,
        ] {
            swatch_subs.push(cx.subscribe(inp, |_, _, ev: &InputEvent, cx| {
                if matches!(ev, InputEvent::Change) {
                    cx.notify();
                }
            }));
        }
        for slider in [&cp_hue, &cp_sat, &cp_light] {
            swatch_subs.push(cx.subscribe_in(
                slider,
                window,
                |this, _, _ev: &SliderEvent, window, cx| {
                    this.apply_active_hsl_sliders(window, cx);
                },
            ));
        }
        Self {
            app,
            section: initial_section,
            section_anim_epoch: 0,
            padding_slider,
            accent_input,
            ct_name,
            ct_bg,
            ct_sidebar,
            ct_surface,
            ct_border,
            ct_fg,
            ct_muted,
            ct_accent,
            open_color_picker: None,
            cp_hue,
            cp_sat,
            cp_light,
            ct_is_dark: defaults.is_dark,
            recording_shortcut: None,
            shortcut_focus: cx.focus_handle(),
            _swatch_subs: swatch_subs,
            _observe,
        }
    }

    fn color_input_for(&self, field: ColorFieldId) -> (&Entity<InputState>, u32) {
        match field {
            ColorFieldId::Accent => (&self.accent_input, 0x2563EB),
            ColorFieldId::Bg => (&self.ct_bg, 0x1E1E1E),
            ColorFieldId::Sidebar => (&self.ct_sidebar, 0x171717),
            ColorFieldId::Surface => (&self.ct_surface, 0x252525),
            ColorFieldId::Border => (&self.ct_border, 0x2E2E2E),
            ColorFieldId::Fg => (&self.ct_fg, 0xE5E5E5),
            ColorFieldId::Muted => (&self.ct_muted, 0x909090),
            ColorFieldId::CtAccent => (&self.ct_accent, 0x60A5FA),
        }
    }

    fn sync_hsl_sliders_for(&mut self, field: ColorFieldId, window: &mut Window, cx: &mut Context<Self>) {
        let (inp, fallback) = self.color_input_for(field);
        let raw = inp.read(cx).value().to_string();
        let val = parse_hex_rgb(&raw).unwrap_or(fallback);
        let (h, s, l) = rgb_to_hsl(val);
        self.cp_hue.update(cx, |st, cx| st.set_value(SliderValue::Single(h.round()), window, cx));
        self.cp_sat.update(cx, |st, cx| st.set_value(SliderValue::Single((s * 100.0).round()), window, cx));
        self.cp_light.update(cx, |st, cx| st.set_value(SliderValue::Single((l * 100.0).round()), window, cx));
    }

    fn toggle_color_picker(&mut self, field: ColorFieldId, window: &mut Window, cx: &mut Context<Self>) {
        if self.open_color_picker == Some(field) {
            self.open_color_picker = None;
        } else {
            self.open_color_picker = Some(field);
            self.sync_hsl_sliders_for(field, window, cx);
        }
        cx.notify();
    }

    fn apply_picked_color(
        &mut self,
        field: ColorFieldId,
        hex: String,
        close_after: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (inp, _) = self.color_input_for(field);
        let inp = inp.clone();
        inp.update(cx, |s, cx| s.set_value(&hex, window, cx));
        if field == ColorFieldId::Accent {
            let app = self.app.clone();
            app.update(cx, |this, cx| {
                this.set_custom_accent(Some(hex.clone()), window, cx);
            });
        }
        if close_after {
            self.open_color_picker = None;
        } else {
            self.sync_hsl_sliders_for(field, window, cx);
        }
        cx.notify();
    }

    fn apply_active_hsl_sliders(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(field) = self.open_color_picker else {
            return;
        };
        let h = self.cp_hue.read(cx).value().start();
        let s = self.cp_sat.read(cx).value().start() / 100.0;
        let l = self.cp_light.read(cx).value().start() / 100.0;
        let hex = format_hex_rgb(hsl_to_rgb(h, s, l));
        let (inp, _) = self.color_input_for(field);
        let inp = inp.clone();
        inp.update(cx, |st, cx| st.set_value(&hex, window, cx));
        if field == ColorFieldId::Accent {
            let app = self.app.clone();
            app.update(cx, |this, cx| {
                this.set_custom_accent(Some(hex.clone()), window, cx);
            });
        }
        cx.notify();
    }

    fn nav_item(
        &self,
        id: &'static str,
        target: SettingsSection,
        icon: LucideIcon,
        label: &'static str,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme();
        let active = self.section == target;

        h_flex()
            .id(id)
            .relative()
            .w_full()
            .h(px(34.))
            .pl_3()
            .pr_2p5()
            .gap_2p5()
            .items_center()
            .rounded_md()
            .cursor_pointer()
            .when(active, |this| {
                this.bg(theme.sidebar_accent)
                    .text_color(theme.sidebar_accent_foreground)
                    .font_medium()
            })
            .when(!active, |this| {
                this.text_color(theme.sidebar_foreground)
                    .hover(|s| s.bg(theme.sidebar_accent.opacity(0.6)))
            })
            .on_click(cx.listener(move |this, _, _, cx| {
                if this.section != target {
                    this.section = target;
                    this.section_anim_epoch = this.section_anim_epoch.wrapping_add(1);
                    this.recording_shortcut = None;
                    cx.notify();
                }
            }))
            .when(active, |this| {
                this.child(
                    div()
                        .absolute()
                        .left_0()
                        .top(px(9.))
                        .w(px(3.))
                        .h(px(16.))
                        .rounded_full()
                        .bg(theme.primary),
                )
            })
            .child(
                div()
                    .size(px(16.))
                    .relative()
                    .top(px(1.5))
                    .flex()
                    .items_center()
                    .justify_center()
                    .flex_shrink_0()
                    .child(
                        Icon::from(icon)
                            .size(px(14.))
                            .text_color(if active {
                                theme.foreground
                            } else {
                                theme.muted_foreground
                            }),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .text_sm()
                    .line_height(relative(1.0))
                    .child(label),
            )
    }

    fn save_custom_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.ct_name.read(cx).value().trim().to_string();
        if name.is_empty() {
            window.push_notification("Custom theme name cannot be empty.", cx);
            return;
        }
        let checks = [
            ("Background", self.ct_bg.read(cx).value().to_string()),
            ("Sidebar", self.ct_sidebar.read(cx).value().to_string()),
            ("Surface", self.ct_surface.read(cx).value().to_string()),
            ("Border", self.ct_border.read(cx).value().to_string()),
            ("Text", self.ct_fg.read(cx).value().to_string()),
            ("Muted", self.ct_muted.read(cx).value().to_string()),
            ("Accent", self.ct_accent.read(cx).value().to_string()),
        ];
        for (field, val) in &checks {
            if parse_hex_rgb(val).is_none() {
                window.push_notification(
                    format!("{field} color must be a valid #RRGGBB hex value."),
                    cx,
                );
                return;
            }
        }

        let custom = CustomTheme {
            name: name.clone(),
            is_dark: self.ct_is_dark,
            background: checks[0].1.clone(),
            sidebar: checks[1].1.clone(),
            surface: checks[2].1.clone(),
            border: checks[3].1.clone(),
            foreground: checks[4].1.clone(),
            muted_foreground: checks[5].1.clone(),
            accent: checks[6].1.clone(),
        };

        self.app.update(cx, |app, cx| {
            if let Some(existing) = app.config.custom_themes.iter_mut().find(|c| c.name == name) {
                *existing = custom;
            } else {
                app.config.custom_themes.push(custom);
            }
            app.config.custom_accent = None;
            app.select_custom_theme(&name, window, cx);
        });
        window.push_notification(format!("Saved & applied \"{name}\""), cx);
    }
}

impl Render for SettingsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = self.app.clone();
        let cfg = view.read(cx).config.clone();
        let theme = cx.theme().clone();
        let effective_dir = cfg.preferred_save_dir();
        let vault_dir_label = cfg.active_vault_dir().display().to_string();
        let default_dir_label = cfg
            .default_save_dir
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "System Default (Documents)".to_string());
        let last_dir_label = cfg
            .last_save_dir
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "None yet".to_string());

        let (section_title, section_subtitle) = match self.section {
            SettingsSection::Appearance => (
                "Appearance",
                "Customize typography, indentation guides, wrap, and motion accessibility.",
            ),
            SettingsSection::Themes => (
                "Themes & Accent",
                "Pick a built-in theme, customize accent colour, or build your own palette.",
            ),
            SettingsSection::VaultFiles => (
                "Vault & Files",
                "Configure your Vault folder and default save location.",
            ),
            SettingsSection::SavingStatus => (
                "Saving & Status",
                "Control debounced auto-save, session restore, and status bar display.",
            ),
            SettingsSection::Shortcuts => (
                "Keyboard Shortcuts",
                "Click Record on any shortcut and press a new key combination.",
            ),
            SettingsSection::About => (
                "About Aksharam",
                "App version, source links, and local paths.",
            ),
        };

        let view_light = view.clone();
        let view_dark = view.clone();
        let view_wrap = view.clone();
        let view_lines = view.clone();
        let view_guides = view.clone();
        let view_pad_reset = view.clone();
        let padding_slider = self.padding_slider.clone();
        let view_mono = view.clone();
        let view_anim = view.clone();
        let view_zoom_out = view.clone();
        let view_zoom_in = view.clone();
        let view_pick_vault = view.clone();
        let view_pick_dir = view.clone();
        let view_clear_dir = view.clone();
        let view_remember = view.clone();
        let view_show_ext = view.clone();
        let view_autosave = view.clone();
        let view_restore = view.clone();
        let view_path_toggle = view.clone();
        let view_tab_indicator = view.clone();
        let view_d1 = view.clone();
        let view_d2 = view.clone();
        let view_d3 = view.clone();

        let body_content: AnyElement = match self.section {
            SettingsSection::Appearance => v_flex()
                .child(setting_row(
                    "Quick Mode",
                    "Switch quickly between Editorial Light and Charcoal Grey",
                    &theme,
                    true,
                    h_flex()
                        .gap_1p5()
                        .child(
                            Button::new("theme-light")
                                .small()
                                .cursor_pointer()
                                .with_variant(if cfg.theme == AppThemeMode::Light {
                                    gpui_kit::component::button::ButtonVariant::Primary
                                } else {
                                    gpui_kit::component::button::ButtonVariant::Secondary
                                })
                                .icon(IconName::Sun)
                                .label("Light")
                                .on_click(move |_, window, cx| {
                                    view_light.update(cx, |this, cx| {
                                        this.select_preset_theme("editorial-light", window, cx);
                                    });
                                }),
                        )
                        .child(
                            Button::new("theme-dark")
                                .small()
                                .cursor_pointer()
                                .with_variant(if cfg.theme == AppThemeMode::Dark {
                                    gpui_kit::component::button::ButtonVariant::Primary
                                } else {
                                    gpui_kit::component::button::ButtonVariant::Secondary
                                })
                                .icon(IconName::Moon)
                                .label("Dark")
                                .on_click(move |_, window, cx| {
                                    view_dark.update(cx, |this, cx| {
                                        this.select_preset_theme("charcoal-grey", window, cx);
                                    });
                                }),
                        ),
                ))
                .child(setting_row(
                    "Font Size",
                    "Adjust editor reading and writing scale",
                    &theme,
                    true,
                    h_flex()
                        .gap_2()
                        .items_center()
                        .child(
                            Button::new("font-minus")
                                .small()
                                .secondary()
                                .cursor_pointer()
                                .icon(IconName::Minus)
                                .on_click(move |_, _, cx| {
                                    view_zoom_out.update(cx, |this, cx| {
                                        this.adjust_font_size(-1.0, cx);
                                    });
                                }),
                        )
                        .child(Label::new(format!("{:.0} px", cfg.font_size)).text_sm())
                        .child(
                            Button::new("font-plus")
                                .small()
                                .secondary()
                                .cursor_pointer()
                                .icon(IconName::Plus)
                                .on_click(move |_, _, cx| {
                                    view_zoom_in.update(cx, |this, cx| {
                                        this.adjust_font_size(1.0, cx);
                                    });
                                }),
                        ),
                ))
                .child(setting_row(
                    "Monospace Font",
                    "Use fixed-width font instead of proportional text",
                    &theme,
                    true,
                    Switch::new("setting-mono")
                        .cursor_pointer()
                        .checked(cfg.monospace_font)
                        .on_change(move |checked, _, cx| {
                            view_mono.update(cx, |this, cx| {
                                this.config.monospace_font = *checked;
                                this.schedule_config_save(cx);
                                cx.notify();
                            });
                        }),
                ))
                .child(setting_row(
                    "Word Wrap",
                    "Wrap long lines to fit the editor width",
                    &theme,
                    true,
                    Switch::new("setting-wrap")
                        .cursor_pointer()
                        .checked(cfg.word_wrap)
                        .on_change(move |_, window, cx| {
                            view_wrap.update(cx, |this, cx| {
                                this.toggle_word_wrap(window, cx);
                            });
                        }),
                ))
                .child(setting_row(
                    "Line Numbers",
                    "Display line numbers in the left gutter",
                    &theme,
                    true,
                    Switch::new("setting-line-numbers")
                        .cursor_pointer()
                        .checked(cfg.show_line_numbers)
                        .on_change(move |_, window, cx| {
                            view_lines.update(cx, |this, cx| {
                                this.toggle_line_numbers(window, cx);
                            });
                        }),
                ))
                .child(setting_row(
                    "Indentation Guides",
                    "Show subtle vertical lines indicating code/text indentation",
                    &theme,
                    true,
                    Switch::new("setting-indent-guides")
                        .cursor_pointer()
                        .checked(cfg.show_indent_guides)
                        .on_change(move |_, window, cx| {
                            view_guides.update(cx, |this, cx| {
                                this.toggle_indent_guides(window, cx);
                            });
                        }),
                ))
                .child({
                    let pad = cfg.clamped_editor_horizontal_padding();
                    let is_default =
                        (pad - AppConfig::DEFAULT_EDITOR_HORIZONTAL_PADDING).abs() < 0.5;
                    let slider = SettingSlider::new(
                        "setting-editor-padding-reset",
                        &padding_slider,
                        format!("{pad:.0} px"),
                    )
                    .accessibility_label("Horizontal Padding")
                    .when(!is_default, |s| {
                        let slider_reset = padding_slider.clone();
                        s.on_reset(move |window, cx| {
                            let default_pad = AppConfig::DEFAULT_EDITOR_HORIZONTAL_PADDING;
                            slider_reset.update(cx, |state, cx| {
                                state.set_value(default_pad, window, cx);
                            });
                            view_pad_reset.update(cx, |this, cx| {
                                this.set_editor_horizontal_padding(default_pad, true, cx);
                            });
                        })
                    });
                    setting_row(
                        "Horizontal Padding",
                        "Left and right reading margin (minimum 10 px, scrollbars stay at pane edge)",
                        &theme,
                        true,
                        slider,
                    )
                })
                .child(setting_row(
                    "Animations",
                    "Smooth fade-in dialogs and sidebar transitions (off = reduced motion)",
                    &theme,
                    false,
                    Switch::new("setting-animations")
                        .cursor_pointer()
                        .checked(cfg.animations_enabled)
                        .on_change(move |checked, _, cx| {
                            view_anim.update(cx, |this, cx| {
                                this.set_animations_enabled(*checked, cx);
                            });
                        }),
                ))
                .into_any_element(),

            SettingsSection::Themes => {
                let active_preset = cfg.effective_preset_id().to_string();
                let active_custom = cfg.active_custom_theme.clone();
                let accent_input = self.accent_input.clone();
                let open_picker = self.open_color_picker;
                let cp_hue = self.cp_hue.clone();
                let cp_sat = self.cp_sat.clone();
                let cp_light = self.cp_light.clone();
                let self_entity = cx.entity().clone();
                let view_accent_apply = view.clone();
                let view_accent_reset = view.clone();

                v_flex()
                    .gap_5()
                    .py_3()
                    // Preloaded Popular Themes
                    .child(
                        v_flex()
                            .gap_2p5()
                            .child(Label::new("Popular Presets").text_sm().font_semibold())
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .gap_2()
                                    .children(THEME_PRESETS.iter().enumerate().map(|(ix, preset)| {
                                        let is_selected = active_custom.is_none()
                                            && active_preset == preset.id;
                                        let id = preset.id;
                                        let view_p = view.clone();
                                        h_flex()
                                            .id(("preset", ix))
                                            .w(px(188.))
                                            .px_3()
                                            .py_2()
                                            .gap_2p5()
                                            .items_center()
                                            .rounded_md()
                                            .border_1()
                                            .border_color(if is_selected {
                                                theme.primary
                                            } else {
                                                theme.border
                                            })
                                            .bg(if is_selected {
                                                theme.secondary
                                            } else {
                                                theme.background
                                            })
                                            .cursor_pointer()
                                            .hover(|s| s.bg(theme.secondary.opacity(0.75)))
                                            .on_click(move |_, window, cx| {
                                                view_p.update(cx, |this, cx| {
                                                    this.select_preset_theme(id, window, cx);
                                                });
                                            })
                                            .child(
                                                h_flex()
                                                    .gap_0p5()
                                                    .items_center()
                                                    .child(
                                                        div()
                                                            .size(px(14.))
                                                            .rounded_sm()
                                                            .border_1()
                                                            .border_color(theme.border)
                                                            .bg(hex_color(preset.background)),
                                                    )
                                                    .child(
                                                        div()
                                                            .size(px(14.))
                                                            .rounded_sm()
                                                            .bg(hex_color(preset.accent)),
                                                    ),
                                            )
                                            .child(
                                                Label::new(preset.name)
                                                    .text_xs()
                                                    .font_medium()
                                                    .truncate(),
                                            )
                                    })),
                            ),
                    )
                    // Custom Accent Color
                    .child(
                        v_flex()
                            .gap_2p5()
                            .pt_3()
                            .border_t_1()
                            .border_color(theme.border)
                            .child(Label::new("Custom Accent Colour").text_sm().font_semibold())
                            .child(
                                h_flex()
                                    .gap_2()
                                    .flex_wrap()
                                    .items_center()
                                    .children(ACCENT_SWATCHES.iter().enumerate().map(|(ix, (_name, hex))| {
                                        let hex_val = parse_hex_rgb(hex).unwrap_or(0x2563eb);
                                        let is_selected = cfg
                                            .custom_accent
                                            .as_deref()
                                            .is_some_and(|a| a.eq_ignore_ascii_case(hex));
                                        let view_sw = view.clone();
                                        let accent_input_sw = accent_input.clone();
                                        let hex_owned = (*hex).to_string();
                                        div()
                                            .id(("swatch", ix))
                                            .size(px(26.))
                                            .rounded_full()
                                            .bg(hex_color(hex_val))
                                            .border_2()
                                            .border_color(if is_selected {
                                                theme.foreground
                                            } else {
                                                theme.border
                                            })
                                            .cursor_pointer()
                                            .on_click(move |_, window, cx| {
                                                accent_input_sw.update(cx, |s, cx| {
                                                    s.set_value(&hex_owned, window, cx);
                                                });
                                                view_sw.update(cx, |this, cx| {
                                                    this.set_custom_accent(
                                                        Some(hex_owned.clone()),
                                                        window,
                                                        cx,
                                                    );
                                                });
                                            })
                                    }))
                                    .child(
                                        h_flex()
                                            .gap_1p5()
                                            .items_center()
                                            .child({
                                                let cur_hex = accent_input.read(cx).value().to_string();
                                                let s_tog = self_entity.clone();
                                                let s_cls = self_entity.clone();
                                                let s_pick = self_entity.clone();
                                                render_color_picker_trigger(
                                                    "cp-trigger-accent",
                                                    "Accent Color",
                                                    &cur_hex,
                                                    0x2563EB,
                                                    open_picker == Some(ColorFieldId::Accent),
                                                    &cp_hue,
                                                    &cp_sat,
                                                    &cp_light,
                                                    move |window, cx| {
                                                        s_tog.update(cx, |this, cx| {
                                                            this.toggle_color_picker(
                                                                ColorFieldId::Accent,
                                                                window,
                                                                cx,
                                                            );
                                                        });
                                                    },
                                                    move |_, cx| {
                                                        s_cls.update(cx, |this, cx| {
                                                            this.open_color_picker = None;
                                                            cx.notify();
                                                        });
                                                    },
                                                    move |hex, close_after, window, cx| {
                                                        s_pick.update(cx, |this, cx| {
                                                            this.apply_picked_color(
                                                                ColorFieldId::Accent,
                                                                hex,
                                                                close_after,
                                                                window,
                                                                cx,
                                                            );
                                                        });
                                                    },
                                                    cx,
                                                )
                                            })
                                            .child(
                                                nice_input_box(&accent_input, true, window, cx)
                                                    .w(px(108.)),
                                            ),
                                    )
                                    .child(
                                        Button::new("apply-accent")
                                            .small()
                                            .secondary()
                                            .cursor_pointer()
                                            .label("Apply")
                                            .on_click(move |_, window, cx| {
                                                let raw = accent_input.read(cx).value().to_string();
                                                if parse_hex_rgb(&raw).is_some() {
                                                    view_accent_apply.update(cx, |this, cx| {
                                                        this.set_custom_accent(
                                                            Some(raw),
                                                            window,
                                                            cx,
                                                        );
                                                    });
                                                } else {
                                                    window.push_notification(
                                                        "Enter a valid #RRGGBB accent hex.",
                                                        cx,
                                                    );
                                                }
                                            }),
                                    )
                                    .when(cfg.custom_accent.is_some(), |this| {
                                        this.child(
                                            Button::new("reset-accent")
                                                .small()
                                                .ghost()
                                                .cursor_pointer()
                                                .label("Reset")
                                                .on_click(move |_, window, cx| {
                                                    view_accent_reset.update(cx, |this, cx| {
                                                        this.set_custom_accent(None, window, cx);
                                                    });
                                                }),
                                        )
                                    }),
                            ),
                    )
                    // Saved Custom Themes
                    .when(!cfg.custom_themes.is_empty(), |this| {
                        this.child(
                            v_flex()
                                .gap_2()
                                .pt_3()
                                .border_t_1()
                                .border_color(theme.border)
                                .child(Label::new("Your Custom Themes").text_sm().font_semibold())
                                .child(h_flex().gap_2().flex_wrap().children(
                                    cfg.custom_themes.iter().enumerate().map(|(ix, ct)| {
                                        let is_selected = active_custom.as_deref()
                                            == Some(ct.name.as_str());
                                        let name = ct.name.clone();
                                        let name_del = ct.name.clone();
                                        let view_sel = view.clone();
                                        let view_del = view.clone();
                                        let bg_hex = parse_hex_rgb(&ct.background).unwrap_or(0x1e1e1e);
                                        let ac_hex = parse_hex_rgb(&ct.accent).unwrap_or(0x60a5fa);

                                        h_flex()
                                            .id(("custom-theme", ix))
                                            .px_2p5()
                                            .py_1p5()
                                            .gap_2()
                                            .items_center()
                                            .rounded_md()
                                            .border_1()
                                            .border_color(if is_selected {
                                                theme.primary
                                            } else {
                                                theme.border
                                            })
                                            .bg(theme.secondary.opacity(0.6))
                                            .cursor_pointer()
                                            .on_click(move |_, window, cx| {
                                                view_sel.update(cx, |this, cx| {
                                                    this.select_custom_theme(&name, window, cx);
                                                });
                                            })
                                            .child(
                                                div()
                                                    .size(px(12.))
                                                    .rounded_sm()
                                                    .bg(hex_color(bg_hex)),
                                            )
                                            .child(
                                                div()
                                                    .size(px(12.))
                                                    .rounded_sm()
                                                    .bg(hex_color(ac_hex)),
                                            )
                                            .child(Label::new(ct.name.clone()).text_xs())
                                            .child(
                                                div()
                                                    .on_mouse_down(
                                                        MouseButton::Left,
                                                        |_, _, cx| cx.stop_propagation(),
                                                    )
                                                    .child(
                                                        Button::new(("del-ct", ix))
                                                            .ghost()
                                                            .xsmall()
                                                            .cursor_pointer()
                                                            .icon(
                                                                Icon::new(IconName::Close)
                                                                    .size(px(12.)),
                                                            )
                                                            .on_click(move |_, window, cx| {
                                                                view_del.update(cx, |this, cx| {
                                                                    this.config
                                                                        .custom_themes
                                                                        .retain(|c| c.name != name_del);
                                                                    if this
                                                                        .config
                                                                        .active_custom_theme
                                                                        .as_deref()
                                                                        == Some(name_del.as_str())
                                                                    {
                                                                        this.config.active_custom_theme = None;
                                                                        apply_config_theme(
                                                                            &this.config,
                                                                            Some(this.cached_mono_font.clone()),
                                                                            window,
                                                                            cx,
                                                                        );
                                                                    }
                                                                    this.schedule_config_save(cx);
                                                                    cx.notify();
                                                                });
                                                            }),
                                                    ),
                                            )
                                    }),
                                )),
                        )
                    })
                    // Custom Theme Builder
                    .child(
                        v_flex()
                            .gap_3()
                            .pt_3()
                            .border_t_1()
                            .border_color(theme.border)
                            .child(Label::new("Custom Theme Builder").text_sm().font_semibold())
                            .child(
                                h_flex()
                                    .gap_3()
                                    .items_center()
                                    .child(
                                        nice_input_box(&self.ct_name, true, window, cx).flex_1(),
                                    )
                                    .child(
                                        h_flex()
                                            .gap_2()
                                            .items_center()
                                            .child(Label::new("Dark Base").text_xs())
                                            .child(
                                                Switch::new("ct-is-dark")
                                                    .cursor_pointer()
                                                    .checked(self.ct_is_dark)
                                                    .on_change(cx.listener(
                                                        |this, checked, _, cx| {
                                                            this.ct_is_dark = *checked;
                                                            cx.notify();
                                                        },
                                                    )),
                                            ),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .gap_2p5()
                                    .children([
                                        ("Background", ColorFieldId::Bg, &self.ct_bg, 0x1E1E1E),
                                        ("Sidebar", ColorFieldId::Sidebar, &self.ct_sidebar, 0x171717),
                                        ("Surface", ColorFieldId::Surface, &self.ct_surface, 0x252525),
                                        ("Border", ColorFieldId::Border, &self.ct_border, 0x2E2E2E),
                                        ("Text", ColorFieldId::Fg, &self.ct_fg, 0xE5E5E5),
                                        ("Muted Text", ColorFieldId::Muted, &self.ct_muted, 0x909090),
                                        ("Accent", ColorFieldId::CtAccent, &self.ct_accent, 0x60A5FA),
                                    ].into_iter().map(|(label, field, inp, fallback)| {
                                        let cur_hex = inp.read(cx).value().to_string();
                                        let s_tog = self_entity.clone();
                                        let s_cls = self_entity.clone();
                                        let s_pick = self_entity.clone();
                                        v_flex()
                                            .w(px(156.))
                                            .gap_1()
                                            .child(Label::new(label).text_xs())
                                            .child(
                                                h_flex()
                                                    .gap_1p5()
                                                    .items_center()
                                                    .child(render_color_picker_trigger(
                                                        ("cp-trigger", field as usize),
                                                        label,
                                                        &cur_hex,
                                                        fallback,
                                                        open_picker == Some(field),
                                                        &cp_hue,
                                                        &cp_sat,
                                                        &cp_light,
                                                        move |window, cx| {
                                                            s_tog.update(cx, |this, cx| {
                                                                this.toggle_color_picker(
                                                                    field, window, cx,
                                                                );
                                                            });
                                                        },
                                                        move |_, cx| {
                                                            s_cls.update(cx, |this, cx| {
                                                                this.open_color_picker = None;
                                                                cx.notify();
                                                            });
                                                        },
                                                        move |hex, close_after, window, cx| {
                                                            s_pick.update(cx, |this, cx| {
                                                                this.apply_picked_color(
                                                                    field,
                                                                    hex,
                                                                    close_after,
                                                                    window,
                                                                    cx,
                                                                );
                                                            });
                                                        },
                                                        cx,
                                                    ))
                                                    .child(
                                                        nice_input_box(inp, true, window, cx)
                                                            .flex_1()
                                                            .min_w_0(),
                                                    ),
                                            )
                                    })),
                            )
                            .child(
                                h_flex().justify_end().child(
                                    Button::new("save-custom-theme")
                                        .small()
                                        .primary()
                                        .cursor_pointer()
                                        .icon(Icon::new(IconName::Check).size(px(14.)))
                                        .label("Save & Apply Theme")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.save_custom_theme(window, cx);
                                        })),
                                ),
                            ),
                    )
                    .into_any_element()
            }

            SettingsSection::VaultFiles => v_flex()
                .child(
                    v_flex()
                        .py_3p5()
                        .gap_2()
                        .border_b_1()
                        .border_color(theme.border)
                        .child(Label::new("Vault Folder").text_sm().font_medium())
                        .child(
                            Label::new("Root folder browsed in the left sidebar tree")
                                .text_xs()
                                .text_color(theme.muted_foreground),
                        )
                        .child(
                            h_flex()
                                .gap_2()
                                .items_center()
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .px_3()
                                        .py_1p5()
                                        .rounded_md()
                                        .bg(theme.secondary)
                                        .text_xs()
                                        .text_color(theme.muted_foreground)
                                        .child(vault_dir_label),
                                )
                                .child(
                                    Button::new("choose-vault-dir")
                                        .small()
                                        .secondary()
                                        .cursor_pointer()
                                        .icon(IconName::FolderOpen)
                                        .label("Change...")
                                        .on_click(move |_, window, cx| {
                                            view_pick_vault.update(cx, |this, cx| {
                                                this.pick_vault_dir(window, cx);
                                            });
                                        }),
                                ),
                        ),
                )
                .child(
                    v_flex()
                        .py_3p5()
                        .gap_2()
                        .border_b_1()
                        .border_color(theme.border)
                        .child(Label::new("Default Save Location").text_sm().font_medium())
                        .child(
                            Label::new("Fallback directory when no recent save folder is set")
                                .text_xs()
                                .text_color(theme.muted_foreground),
                        )
                        .child(
                            h_flex()
                                .gap_2()
                                .items_center()
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .px_3()
                                        .py_1p5()
                                        .rounded_md()
                                        .bg(theme.secondary)
                                        .text_xs()
                                        .text_color(theme.muted_foreground)
                                        .child(default_dir_label),
                                )
                                .child(
                                    Button::new("choose-default-dir")
                                        .small()
                                        .secondary()
                                        .cursor_pointer()
                                        .icon(IconName::FolderOpen)
                                        .label("Choose...")
                                        .on_click(move |_, window, cx| {
                                            view_pick_dir.update(cx, |this, cx| {
                                                this.pick_default_save_dir(window, cx);
                                            });
                                        }),
                                )
                                .when(cfg.default_save_dir.is_some(), |this| {
                                    this.child(
                                        Button::new("reset-default-dir")
                                            .small()
                                            .ghost()
                                            .cursor_pointer()
                                            .label("Reset")
                                            .on_click(move |_, _, cx| {
                                                view_clear_dir.update(cx, |this, cx| {
                                                    this.config.default_save_dir = None;
                                                    this.refresh_vault_tree(cx);
                                                    this.schedule_config_save(cx);
                                                    cx.notify();
                                                });
                                            }),
                                    )
                                }),
                        ),
                )
                .child(setting_row(
                    "Remember Last Folder",
                    "Automatically use the last saved folder for the next save",
                    &theme,
                    true,
                    Switch::new("setting-remember-dir")
                        .cursor_pointer()
                        .checked(cfg.remember_last_save_dir)
                        .on_change(move |checked, _, cx| {
                            view_remember.update(cx, |this, cx| {
                                this.config.remember_last_save_dir = *checked;
                                this.schedule_config_save(cx);
                                cx.notify();
                            });
                        }),
                ))
                .child(setting_row(
                    "Show File Extensions",
                    "Display extensions such as .md and .txt in the sidebar, tabs, and header",
                    &theme,
                    true,
                    Switch::new("setting-show-file-extensions")
                        .cursor_pointer()
                        .checked(cfg.show_file_extensions)
                        .on_change(move |checked, _, cx| {
                            view_show_ext.update(cx, |this, cx| {
                                this.config.show_file_extensions = *checked;
                                this.schedule_config_save(cx);
                                cx.notify();
                            });
                        }),
                ))
                .child(
                    v_flex()
                        .pt_3p5()
                        .gap_1()
                        .child(
                            Label::new(format!("Last saved folder: {last_dir_label}"))
                                .text_xs()
                                .text_color(theme.muted_foreground),
                        )
                        .child(
                            Label::new(format!(
                                "Next save defaults to: {}",
                                effective_dir.display()
                            ))
                            .text_xs()
                            .text_color(theme.foreground),
                        ),
                )
                .into_any_element(),

            SettingsSection::SavingStatus => v_flex()
                .child(setting_row(
                    "Auto-Save Files",
                    "Save file-backed files after typing pauses (reduces SSD wear)",
                    &theme,
                    true,
                    Switch::new("setting-autosave")
                        .cursor_pointer()
                        .checked(cfg.auto_save)
                        .on_change(move |checked, _, cx| {
                            view_autosave.update(cx, |this, cx| {
                                this.config.auto_save = *checked;
                                this.schedule_config_save(cx);
                                cx.notify();
                            });
                        }),
                ))
                .child(setting_row(
                    "Idle Write Delay",
                    "Wait time after last keystroke before auto-saving",
                    &theme,
                    true,
                    h_flex()
                        .gap_1p5()
                        .child(delay_btn(
                            "delay-1500",
                            "1.5s",
                            1500,
                            cfg.auto_save_delay_ms,
                            view_d1,
                        ))
                        .child(delay_btn(
                            "delay-2500",
                            "2.5s",
                            2500,
                            cfg.auto_save_delay_ms,
                            view_d2,
                        ))
                        .child(delay_btn(
                            "delay-5000",
                            "5s",
                            5000,
                            cfg.auto_save_delay_ms,
                            view_d3,
                        )),
                ))
                .child(setting_row(
                    "Restore Session",
                    "Keep open tabs and unsaved scratch drafts across restarts",
                    &theme,
                    true,
                    Switch::new("setting-restore")
                        .cursor_pointer()
                        .checked(cfg.restore_session)
                        .on_change(move |checked, _, cx| {
                            view_restore.update(cx, |this, cx| {
                                this.config.restore_session = *checked;
                                if !*checked {
                                    this.session_store.clear();
                                } else {
                                    this.persist_session_snapshot(cx);
                                }
                                this.schedule_config_save(cx);
                                cx.notify();
                            });
                        }),
                ))
                .child(setting_row(
                    "Show File Path in Editor",
                    "Display full file path and save hints at the bottom-left",
                    &theme,
                    true,
                    Switch::new("setting-status-path")
                        .cursor_pointer()
                        .checked(cfg.show_status_bar_path)
                        .on_change(move |checked, _, cx| {
                            view_path_toggle.update(cx, |this, cx| {
                                this.config.show_status_bar_path = *checked;
                                this.schedule_config_save(cx);
                                cx.notify();
                            });
                        }),
                ))
                .child(setting_row(
                    "Show Tab Save Indicator",
                    "Display the unsaved status dot inside tabs",
                    &theme,
                    false,
                    Switch::new("setting-tab-save-indicator")
                        .cursor_pointer()
                        .checked(cfg.show_tab_save_indicator)
                        .on_change(move |checked, _, cx| {
                            view_tab_indicator.update(cx, |this, cx| {
                                this.config.show_tab_save_indicator = *checked;
                                this.schedule_config_save(cx);
                                cx.notify();
                            });
                        }),
                ))
                .into_any_element(),

            SettingsSection::Shortcuts => {
                let recording = self.recording_shortcut;
                let view_reset_all = view.clone();

                v_flex()
                    .track_focus(&self.shortcut_focus)
                    .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                        let Some(target_action) = this.recording_shortcut else {
                            return;
                        };
                        let key_str = event.keystroke.key.as_str();
                        // Ignore standalone modifier key presses while recording.
                        if matches!(
                            key_str,
                            "control" | "shift" | "alt" | "platform" | "super" | "meta"
                        ) {
                            return;
                        }
                        if key_str == "escape" && !event.keystroke.modifiers.modified() {
                            this.recording_shortcut = None;
                            cx.stop_propagation();
                            cx.notify();
                            return;
                        }
                        let combo = event.keystroke.unparse(gpui_kit::OperatingSystem::Linux);
                        cx.stop_propagation();
                        this.recording_shortcut = None;
                        let ok = this
                            .app
                            .update(cx, |app, cx| app.update_shortcut(target_action, combo.clone(), cx));
                        if !ok {
                            window.push_notification(
                                format!("Could not bind shortcut \"{combo}\""),
                                cx,
                            );
                        }
                        cx.notify();
                    }))
                    .child(
                        h_flex()
                            .pb_3()
                            .justify_between()
                            .items_center()
                            .child(
                                Label::new(if recording.is_some() {
                                    "Press the new key combination now (Esc to cancel)..."
                                } else {
                                    "Click Edit to customize any shortcut."
                                })
                                .text_xs()
                                .text_color(if recording.is_some() {
                                    theme.primary
                                } else {
                                    theme.muted_foreground
                                }),
                            )
                            .child(
                                Button::new("reset-all-shortcuts")
                                    .small()
                                    .ghost()
                                    .cursor_pointer()
                                    .label("Reset All Defaults")
                                    .on_click(move |_, _, cx| {
                                        view_reset_all.update(cx, |this, cx| {
                                            this.reset_all_shortcuts(cx);
                                        });
                                    }),
                            ),
                    )
                    .children(ShortcutAction::ALL.iter().enumerate().map(|(ix, &action)| {
                        let current = cfg.shortcuts.get(action);
                        let is_recording = recording == Some(action);
                        let is_default = current == action.default_binding();
                        let last = ix + 1 == ShortcutAction::ALL.len();
                        let view_reset_one = view.clone();

                        h_flex()
                            .py_2p5()
                            .items_center()
                            .justify_between()
                            .when(!last, |this| this.border_b_1().border_color(theme.border))
                            .child(Label::new(action.label()).text_sm())
                            .child(
                                h_flex()
                                    .gap_2()
                                    .items_center()
                                    .child(
                                        div()
                                            .px_2p5()
                                            .py_1()
                                            .rounded_md()
                                            .bg(if is_recording {
                                                theme.primary.opacity(0.18)
                                            } else {
                                                theme.secondary
                                            })
                                            .border_1()
                                            .border_color(if is_recording {
                                                theme.primary
                                            } else {
                                                theme.border
                                            })
                                            .text_xs()
                                            .text_color(theme.foreground)
                                            .child(if is_recording {
                                                "Listening...".to_string()
                                            } else {
                                                current
                                            }),
                                    )
                                    .child(
                                        Button::new(("edit-sc", ix))
                                            .small()
                                            .secondary()
                                            .cursor_pointer()
                                            .label(if is_recording { "Cancel" } else { "Edit" })
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                if this.recording_shortcut == Some(action) {
                                                    this.recording_shortcut = None;
                                                } else {
                                                    this.recording_shortcut = Some(action);
                                                    this.shortcut_focus.focus(window, cx);
                                                }
                                                cx.notify();
                                            })),
                                    )
                                    .when(!is_default, |this| {
                                        this.child(
                                            Button::new(("reset-sc", ix))
                                                .small()
                                                .ghost()
                                                .cursor_pointer()
                                                .label("Reset")
                                                .on_click(move |_, _, cx| {
                                                    view_reset_one.update(cx, |this, cx| {
                                                        this.update_shortcut(
                                                            action,
                                                            action.default_binding().to_string(),
                                                            cx,
                                                        );
                                                    });
                                                }),
                                        )
                                    }),
                            )
                    }))
                    .into_any_element()
            }

            SettingsSection::About => {
                let config_path_label = AppConfig::config_file_path().display().to_string();
                let is_dark = theme.mode.is_dark();

                v_flex()
                    .w_full()
                    .flex_1()
                    .min_h_0()
                    .items_center()
                    .justify_between()
                    // Centered identity block occupying the generous middle space
                    .child(
                        v_flex()
                            .flex_1()
                            .w_full()
                            .items_center()
                            .justify_center()
                            .gap_3()
                            .child(img("icons/aksharam.png").size(px(64.)).flex_shrink_0())
                            .child(
                                v_flex()
                                    .items_center()
                                    .gap_1p5()
                                    .child(
                                        Label::new(brand::APP_NAME)
                                            .text_xl()
                                            .font_semibold()
                                            .text_color(theme.foreground),
                                    )
                                    .child(
                                        div()
                                            .id("about-version-copy")
                                            .cursor_pointer()
                                            .text_xs()
                                            .text_color(theme.muted_foreground)
                                            .hover(|s| s.text_color(theme.foreground))
                                            .tooltip(|window, cx| {
                                                Tooltip::new("Click to copy version")
                                                    .build(window, cx)
                                            })
                                            .on_click(|_, window, cx| {
                                                let value = format!(
                                                    "{} {}",
                                                    brand::APP_NAME,
                                                    brand::APP_VERSION
                                                );
                                                cx.write_to_clipboard(ClipboardItem::new_string(
                                                    value,
                                                ));
                                                window.push_notification("Copied version", cx);
                                            })
                                            .child(format!("Version {}", brand::APP_VERSION)),
                                    )
                                    .child(
                                        Label::new(brand::APP_DESCRIPTION)
                                            .pt_0p5()
                                            .text_xs()
                                            .text_color(theme.muted_foreground),
                                    ),
                            )
                            .child(
                                h_flex()
                                    .pt_1()
                                    .gap_2()
                                    .items_center()
                                    .justify_center()
                                    .child(
                                        Button::new("about-github-repo")
                                            .small()
                                            .outline()
                                            .cursor_pointer()
                                            .icon(Icon::new(LucideIcon::Github))
                                            .label("GitHub")
                                            .tooltip(format!(
                                                "{}/{}",
                                                brand::AUTHOR_HANDLE,
                                                brand::APP_SLUG
                                            ))
                                            .on_click(|_, _, cx| cx.open_url(brand::REPO_URL)),
                                    )
                                    .child(
                                        Button::new("about-report-bug")
                                            .small()
                                            .outline()
                                            .cursor_pointer()
                                            .icon(Icon::new(LucideIcon::Bug))
                                            .label("Report a Bug")
                                            .on_click(|_, _, cx| cx.open_url(brand::ISSUES_URL)),
                                    ),
                            ),
                    )
                    // Bottom-anchored Config & Active Vault paths + footer links
                    .child(
                        v_flex()
                            .w_full()
                            .flex_shrink_0()
                            .gap_3p5()
                            .child(
                                v_flex()
                                    .w_full()
                                    .rounded_lg()
                                    .border_1()
                                    .border_color(theme.border)
                                    .bg(theme.background)
                                    .overflow_hidden()
                                    .child(about_meta_row(
                                        "about-meta-config",
                                        "Config File",
                                        &config_path_label,
                                        true,
                                        true,
                                        true,
                                        &theme,
                                    ))
                                    .child(about_meta_row(
                                        "about-meta-vault",
                                        "Active Vault",
                                        &vault_dir_label,
                                        true,
                                        true,
                                        false,
                                        &theme,
                                    )),
                            )
                            .child(
                                h_flex()
                                    .w_full()
                                    .px_1()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        h_flex()
                                            .items_center()
                                            .text_xs()
                                            .font_medium()
                                            .text_color(theme.foreground)
                                            .child(brand::built_with_prefix(is_dark))
                                            .child(
                                                div()
                                                    .id("about-author-link")
                                                    .cursor_pointer()
                                                    .underline()
                                                    .hover(|s| s.opacity(0.75))
                                                    .on_click(|_, _, cx| {
                                                        cx.open_url(brand::AUTHOR_URL)
                                                    })
                                                    .child(brand::AUTHOR_HANDLE),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .id("about-license-link")
                                            .cursor_pointer()
                                            .text_xs()
                                            .text_color(theme.muted_foreground)
                                            .underline()
                                            .hover(|s| s.text_color(theme.foreground))
                                            .on_click(|_, _, cx| cx.open_url(brand::LICENSE_URL))
                                            .child("MIT License"),
                                    ),
                            ),
                    )
                    .into_any_element()
            }
        };

        let dialog_radius = theme.radius_lg;

        h_flex()
            .w_full()
            .h(px(580.))
            .rounded(dialog_radius)
            .overflow_hidden()
            // Left Navigation Rail
            .child(
                v_flex()
                    .w(px(216.))
                    .h_full()
                    .flex_shrink_0()
                    .bg(theme.sidebar)
                    .rounded_tl(dialog_radius)
                    .rounded_bl(dialog_radius)
                    .border_r_1()
                    .border_color(theme.sidebar_border)
                    .p_4()
                    .justify_between()
                    .child(
                        v_flex()
                            .gap_4()
                            .child(
                                Label::new("Settings")
                                    .text_base()
                                    .font_semibold()
                                    .px_3()
                                    .text_color(theme.foreground),
                            )
                            .child(
                                v_flex()
                                    .gap_1()
                                    .child(
                                        div()
                                            .px_3()
                                            .pb_1()
                                            .text_xs()
                                            .font_medium()
                                            .text_color(theme.muted_foreground)
                                            .child("Preferences"),
                                    )
                                    .child(self.nav_item(
                                        "nav-appearance",
                                        SettingsSection::Appearance,
                                        LucideIcon::SlidersHorizontal,
                                        "Appearance",
                                        cx,
                                    ))
                                    .child(self.nav_item(
                                        "nav-themes",
                                        SettingsSection::Themes,
                                        LucideIcon::Palette,
                                        "Themes & Accent",
                                        cx,
                                    ))
                                    .child(self.nav_item(
                                        "nav-vault",
                                        SettingsSection::VaultFiles,
                                        LucideIcon::FolderOpen,
                                        "Vault & Files",
                                        cx,
                                    ))
                                    .child(self.nav_item(
                                        "nav-saving",
                                        SettingsSection::SavingStatus,
                                        LucideIcon::Save,
                                        "Saving & Status",
                                        cx,
                                    ))
                                    .child(self.nav_item(
                                        "nav-shortcuts",
                                        SettingsSection::Shortcuts,
                                        LucideIcon::Keyboard,
                                        "Shortcuts",
                                        cx,
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .pt_3()
                            .border_t_1()
                            .border_color(theme.sidebar_border)
                            .child(self.nav_item(
                                "nav-about",
                                SettingsSection::About,
                                LucideIcon::Info,
                                "About",
                                cx,
                            )),
                    ),
            )
            // Right Content Pane (top-right X close only, no redundant bottom Close button)
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .bg(theme.background)
                    .rounded_tr(dialog_radius)
                    .rounded_br(dialog_radius)
                    .child(
                        h_flex()
                            .px_6()
                            .py_4()
                            .rounded_tr(dialog_radius)
                            .border_b_1()
                            .border_color(theme.border)
                            .items_start()
                            .justify_between()
                            .child(
                                v_flex()
                                    .gap_1()
                                    .child(Label::new(section_title).text_base().font_semibold())
                                    .when(!section_subtitle.is_empty(), |this| {
                                        this.child(
                                            Label::new(section_subtitle)
                                                .text_xs()
                                                .text_color(theme.muted_foreground),
                                        )
                                    }),
                            )
                            .child(
                                Button::new("settings-x")
                                    .ghost()
                                    .small()
                                    .cursor_pointer()
                                    .icon(Icon::new(IconName::Close).size(px(16.)))
                                    .on_click(|_, window, cx| {
                                        window.close_dialog(cx);
                                    }),
                            ),
                    )
                    .child(if self.section == SettingsSection::About {
                        v_flex()
                            .flex_1()
                            .min_h_0()
                            .rounded_br(dialog_radius)
                            .px_6()
                            .pt_3()
                            .pb_4()
                            .child(if cfg.animations_enabled && self.section_anim_epoch > 0 {
                                v_flex()
                                    .flex_1()
                                    .min_h_0()
                                    .child(body_content)
                                    .with_animation(
                                        ("settings-tab-fade", self.section_anim_epoch),
                                        Animation::new(Duration::from_millis(150))
                                            .with_easing(ease_out_cubic),
                                        |this, delta| this.opacity(0.35 + 0.65 * delta),
                                    )
                                    .into_any_element()
                            } else {
                                body_content
                            })
                            .into_any_element()
                    } else {
                        div()
                            .flex_1()
                            .min_h_0()
                            .rounded_br(dialog_radius)
                            .overflow_y_scrollbar()
                            .px_6()
                            .py_3()
                            .child(if cfg.animations_enabled && self.section_anim_epoch > 0 {
                                div()
                                    .child(body_content)
                                    .with_animation(
                                        ("settings-tab-fade", self.section_anim_epoch),
                                        Animation::new(Duration::from_millis(150))
                                            .with_easing(ease_out_cubic),
                                        |this, delta| this.opacity(0.35 + 0.65 * delta),
                                    )
                                    .into_any_element()
                            } else {
                                body_content
                            })
                            .into_any_element()
                    }),
            )
    }
}

fn nice_input_box(
    state: &Entity<InputState>,
    small: bool,
    window: &Window,
    cx: &App,
) -> gpui_kit::Div {
    let theme = cx.theme();
    let focused = state.read(cx).focus_handle(cx).is_focused(window);
    h_flex()
        .w_full()
        .h(px(if small { 28. } else { 34. }))
        .px_2p5()
        .items_center()
        .rounded(px(6.))
        .bg(theme.background)
        .border_1()
        .border_color(if focused {
            theme.primary.opacity(0.85)
        } else {
            theme.border
        })
        .child(
            Input::new(state)
                .appearance(false)
                .focus_bordered(false)
                .when(small, |i| i.small()),
        )
}



fn about_meta_row(
    id: &'static str,
    label: &str,
    value: &str,
    mono: bool,
    copyable: bool,
    divider: bool,
    theme: &Theme,
) -> impl IntoElement {
    let copied_label = label.to_string();
    let copied_value = value.to_string();
    let base = h_flex()
        .w_full()
        .h(px(34.))
        .px_3()
        .gap_3()
        .items_center()
        .justify_between()
        .when(divider, |this| this.border_b_1().border_color(theme.border))
        .child(
            Label::new(label.to_string())
                .text_xs()
                .font_medium()
                .text_color(theme.muted_foreground)
                .flex_shrink_0(),
        )
        .child(
            h_flex()
                .flex_1()
                .min_w_0()
                .gap_1p5()
                .items_center()
                .justify_end()
                .child(
                    div()
                        .min_w_0()
                        .text_xs()
                        .text_color(theme.foreground)
                        .when(mono, |this| {
                            this.font_family(theme.mono_font_family.clone())
                        })
                        .truncate()
                        .child(value.to_string()),
                )
                .when(copyable, |this| {
                    this.child(
                        Icon::new(LucideIcon::Copy)
                            .size(px(12.))
                            .text_color(theme.muted_foreground.opacity(0.75)),
                    )
                }),
        );

    if copyable {
        base.id(id)
            .cursor_pointer()
            .hover(|s| s.bg(theme.secondary.opacity(0.55)))
            .on_click(move |_, window, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(copied_value.clone()));
                window.push_notification(format!("Copied {copied_label}"), cx);
            })
            .into_any_element()
    } else {
        base.into_any_element()
    }
}

fn setting_row(
    title: &str,
    description: &str,
    theme: &Theme,
    divider: bool,
    control: impl IntoElement,
) -> impl IntoElement {
    h_flex()
        .py_3p5()
        .gap_4()
        .items_center()
        .justify_between()
        .when(divider, |this| this.border_b_1().border_color(theme.border))
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .gap_0p5()
                .child(Label::new(title.to_string()).text_sm().font_medium())
                .child(
                    Label::new(description.to_string())
                        .text_xs()
                        .text_color(theme.muted_foreground),
                ),
        )
        .child(div().flex_shrink_0().child(control))
}

fn delay_btn(
    id: &'static str,
    label: &'static str,
    ms: u64,
    current_ms: u64,
    view: Entity<AksharamApp>,
) -> impl IntoElement {
    let active = current_ms == ms;
    Button::new(id)
        .small()
        .cursor_pointer()
        .with_variant(if active {
            gpui_kit::component::button::ButtonVariant::Primary
        } else {
            gpui_kit::component::button::ButtonVariant::Secondary
        })
        .label(label)
        .on_click(move |_, _, cx| {
            view.update(cx, |this, cx| {
                this.config.auto_save_delay_ms = ms;
                this.schedule_config_save(cx);
                cx.notify();
            });
        })
}

impl Focusable for AksharamApp {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for AksharamApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.first_run_pending {
            return self.render_welcome_screen(window, cx);
        }
        let radii = window_corner_radii(window, cx);
        let sidebar_open = self.sidebar_open;
        let sidebar_el = if sidebar_open || (self.config.animations_enabled && self.sidebar_anim_epoch > 0)
        {
            Some(self.render_sidebar(radii.bottom_left, window, cx))
        } else {
            None
        };
        let find_bar_el = if self.search_open {
            Some(self.render_find_bar(window, cx))
        } else {
            None
        };
        if let Some(active_tab_ref) = self.tabs.get(self.active_tab) {
            let active_editor = active_tab_ref.editor.clone();
            let is_md = active_tab_ref.is_markdown();
            let editor_style = {
                let t = cx.theme();
                InputEditorStyle {
                    foreground: t.foreground,
                    muted_foreground: t.muted_foreground,
                    background: t
                        .highlight_theme
                        .style
                        .editor_background
                        .unwrap_or(t.background),
                    border: t.border,
                    selection: t.selection,
                    caret: t.caret,
                    diagnostics: DiagnosticColors::default(),
                    highlight_styles: if is_md {
                        MarkdownStyleResolver::shared(
                            t.foreground,
                            t.muted_foreground,
                            t.primary,
                            t.secondary,
                        )
                    } else {
                        t.highlight_theme.clone()
                    },
                    editor_invisible: t.highlight_theme.style.editor_invisible,
                    editor_active_line: t.highlight_theme.style.editor_active_line,
                    editor_gutter_background: t.highlight_theme.style.editor_gutter_background,
                    fold_icon_renderer: None,
                }
            };
            let pad_x = self.config.clamped_editor_horizontal_padding();
            let paddings = Edges {
                top: px(20.),
                right: px(pad_x),
                bottom: px(40.),
                left: px(pad_x),
            };
            active_editor.update(cx, |state, _| {
                state.set_editor_style(editor_style);
                state.set_editor_paddings(paddings);
            });
        }
        let theme = cx.theme();
        let active_tab = self.active_tab();
        let stats = active_tab.map(|t| t.stats).unwrap_or_default();
        let active_title = active_tab
            .map(|t| t.display_label(self.config.show_file_extensions))
            .unwrap_or_else(|| brand::APP_NAME.to_string());
        let active_dirty = active_tab.is_some_and(|t| t.dirty);
        let bottom_fade_alpha = active_tab.map_or(0.0, |t| t.bottom_fade_alpha(cx));
        let is_editing_header = active_tab
            .is_some_and(|t| self.editing_header_tab.as_deref() == Some(t.id.as_str()));
        let active_path_label = active_tab
            .and_then(|t| t.file_path.as_ref())
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| {
                format!("Saves to {}", self.config.preferred_save_dir().display())
            });
        let editor_font = if self.config.monospace_font {
            self.cached_mono_font.clone()
        } else {
            theme.font_family.clone()
        };

        let view = cx.entity().clone();
        let view_ctx = cx.entity().clone();
        let controls_mode = titlebar_controls_mode(
            cfg!(target_os = "windows"),
            matches!(window.window_decorations(), Decorations::Client { .. }),
        );

        v_flex()
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .rounded_tl(radii.top_left)
            .rounded_tr(radii.top_right)
            .rounded_bl(radii.bottom_left)
            .rounded_br(radii.bottom_right)
            .overflow_hidden()
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(|this, _: &NewTab, window, cx| {
                this.create_implicit_untitled_tab(window, cx);
                this.persist_session_snapshot(cx);
            }))
            .on_action(cx.listener(|this, _: &OpenFile, window, cx| {
                this.open_files_dialog(window, cx);
            }))
            .on_action(cx.listener(|this, _: &SaveFile, window, cx| {
                this.save_tab(this.active_tab, false, false, window, cx);
            }))
            .on_action(cx.listener(|this, _: &SaveFileAs, window, cx| {
                this.save_tab(this.active_tab, true, false, window, cx);
            }))
            .on_action(cx.listener(|this, _: &CloseTab, window, cx| {
                this.request_close_tab(this.active_tab, window, cx);
            }))
            .on_action(cx.listener(|this, _: &NextTab, window, cx| {
                if !this.tabs.is_empty() {
                    let next = (this.active_tab + 1) % this.tabs.len();
                    this.switch_to_tab(next, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &PrevTab, window, cx| {
                if !this.tabs.is_empty() {
                    let prev = if this.active_tab == 0 {
                        this.tabs.len() - 1
                    } else {
                        this.active_tab - 1
                    };
                    this.switch_to_tab(prev, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &FindInTab, window, cx| {
                this.open_find_bar(false, window, cx);
            }))
            .on_action(cx.listener(|this, _: &ReplaceInTab, window, cx| {
                this.open_find_bar(true, window, cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleSidebar, _, cx| {
                this.toggle_sidebar(cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleTheme, window, cx| {
                this.toggle_theme(window, cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleWordWrap, window, cx| {
                this.toggle_word_wrap(window, cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleLineNumbers, window, cx| {
                this.toggle_line_numbers(window, cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleIndentGuides, window, cx| {
                this.toggle_indent_guides(window, cx);
            }))
            .on_action(cx.listener(|_, _: &ToggleFullscreen, window, _| {
                window.toggle_fullscreen();
            }))
            .on_action(cx.listener(|this, _: &OpenSettings, window, cx| {
                this.open_settings_dialog(window, cx);
            }))
            .on_action(cx.listener(|this, _: &ZoomIn, _, cx| {
                this.adjust_font_size(1.0, cx);
            }))
            .on_action(cx.listener(|this, _: &ZoomOut, _, cx| {
                this.adjust_font_size(-1.0, cx);
            }))
            .on_action(cx.listener(|this, _: &ZoomReset, _, cx| {
                this.config.font_size = 16.0;
                this.schedule_config_save(cx);
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &QuitApp, window, cx| {
                this.capture_window_state(window);
                this.flush_on_exit(cx);
                cx.quit();
            }))
            // 1. Unified Header / TitleBar with compact rounded window control hover zones
            .child(
                TitleBar::new()
                    .h(px(46.))
                    .window_controls(controls_mode == TitleBarControlsMode::BuiltIn)
                    .rounded_tl(radii.top_left)
                    .rounded_tr(radii.top_right)
                    .child(
                        h_flex()
                            .w_full()
                            .h_full()
                            .items_center()
                            .child(
                                h_flex()
                                    .id("tb-left-group")
                                    .gap_1p5()
                                    .items_center()
                                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                        cx.stop_propagation();
                                    })
                                    .on_click(|_, _, cx| {
                                        cx.stop_propagation();
                                    })
                                    .child(
                                        Button::new("tb-sidebar")
                                            .ghost()
                                            .cursor_pointer()
                                            .icon(
                                                Icon::new(if sidebar_open {
                                                    IconName::PanelLeftClose
                                                } else {
                                                    IconName::PanelLeft
                                                })
                                                .size(px(18.)),
                                            )
                                            .tooltip("Toggle Vault Sidebar (Ctrl+B)")
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.toggle_sidebar(cx);
                                            })),
                                    )
                                    .child(
                                        Button::new("tb-open")
                                            .ghost()
                                            .cursor_pointer()
                                            .icon(Icon::new(IconName::FolderOpen).size(px(18.)))
                                            .tooltip("Open File (Ctrl+O)")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.open_files_dialog(window, cx);
                                            })),
                                    )
                                    .child(
                                        Button::new("tb-save")
                                            .ghost()
                                            .cursor_pointer()
                                            .icon(Icon::from(LucideIcon::Save).size(px(18.)))
                                            .tooltip("Save (Ctrl+S)")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.save_tab(
                                                    this.active_tab,
                                                    false,
                                                    false,
                                                    window,
                                                    cx,
                                                );
                                            })),
                                    )
                                    .child(
                                        Button::new("tb-save-as")
                                            .ghost()
                                            .cursor_pointer()
                                            .icon(Icon::from(LucideIcon::SaveAll).size(px(18.)))
                                            .tooltip("Save As... (Ctrl+Shift+S)")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.save_tab(
                                                    this.active_tab,
                                                    true,
                                                    false,
                                                    window,
                                                    cx,
                                                );
                                            })),
                                    )
                                    .child(
                                        div()
                                            .h(px(18.))
                                            .w(px(1.))
                                            .mx_1()
                                            .bg(theme.border),
                                    )
                                    // Borderless Editable Filename in Header
                                    .child(
                                        h_flex()
                                            .gap_2()
                                            .items_center()
                                            .when(is_editing_header, |this| {
                                                this.when_some(
                                                    self.header_rename_input.clone(),
                                                    |this, input| {
                                                        this.child(
                                                            div()
                                                                .w(px(210.))
                                                                .px_2()
                                                                .py_0p5()
                                                                .rounded_md()
                                                                .bg(theme.secondary.opacity(0.65))
                                                                .border_b_1()
                                                                .border_color(theme.primary)
                                                                .on_action(cx.listener(
                                                                    |this,
                                                                     _: &Escape,
                                                                     window,
                                                                     cx| {
                                                                        this.cancel_header_rename();
                                                                        this.focus_active_editor(
                                                                            window, cx,
                                                                        );
                                                                        cx.notify();
                                                                    },
                                                                ))
                                                                .child(
                                                                    Input::new(&input)
                                                                        .small()
                                                                        .appearance(false)
                                                                        .focus_bordered(false)
                                                                        .bordered(false)
                                                                        .focus_bordered(false),
                                                                ),
                                                        )
                                                    },
                                                )
                                            })
                                            .when(!is_editing_header, |this| {
                                                this.child(
                                                    h_flex()
                                                        .id("header-filename-btn")
                                                        .gap_1p5()
                                                        .items_center()
                                                        .px_2()
                                                        .py_1()
                                                        .rounded_md()
                                                        .cursor_pointer()
                                                        .hover(|s| s.bg(theme.secondary))
                                                        .on_click(cx.listener(
                                                            |this, _, window, cx| {
                                                                this.begin_header_rename(
                                                                    window, cx,
                                                                );
                                                            },
                                                        ))
                                                        .child(
                                                            Label::new(active_title)
                                                                .text_sm()
                                                                .font_medium()
                                                                .text_color(theme.foreground),
                                                        ),
                                                )
                                            })
                                            .when(active_dirty, |this| {
                                                this.child(
                                                    div()
                                                        .px_2()
                                                        .py_0p5()
                                                        .rounded_full()
                                                        .bg(theme.secondary)
                                                        .text_xs()
                                                        .text_color(theme.muted_foreground)
                                                        .child("Edited"),
                                                )
                                            }),
                                    ),
                            )
                            // Empty spacer that maximizes/restores on double-click
                            .child(
                                div()
                                    .id("tb-empty-spacer")
                                    .flex_1()
                                    .h_full()
                                    .on_click(|ev, window, _| {
                                        if !cfg!(target_os = "windows") && ev.click_count() == 2 {
                                            window.zoom_window();
                                        }
                                    }),
                            )
                            .child(
                                h_flex()
                                    .id("tb-right-group")
                                    .h_full()
                                    .gap_1()
                                    .items_center()
                                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                        cx.stop_propagation();
                                    })
                                    .on_click(|_, _, cx| {
                                        cx.stop_propagation();
                                    })
                                    .child(
                                        Button::new("tb-find")
                                            .ghost()
                                            .cursor_pointer()
                                            .icon(Icon::new(IconName::Search).size(px(17.)))
                                            .tooltip("Find & Replace (Ctrl+H)")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.open_find_bar(true, window, cx);
                                            })),
                                    )
                                    .child(
                                        Button::new("tb-wrap")
                                            .ghost()
                                            .cursor_pointer()
                                            .icon(
                                                Icon::from(LucideIcon::TextWrap).size(px(17.)),
                                            )
                                            .tooltip(if self.config.word_wrap {
                                                "Word Wrap: On (Alt+Z)"
                                            } else {
                                                "Word Wrap: Off (Alt+Z)"
                                            })
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.toggle_word_wrap(window, cx);
                                            })),
                                    )
                                    .child(
                                        Button::new("tb-theme")
                                            .ghost()
                                            .cursor_pointer()
                                            .icon(
                                                Icon::new(match self.config.theme {
                                                    AppThemeMode::Dark => IconName::Sun,
                                                    AppThemeMode::Light => IconName::Moon,
                                                })
                                                .size(px(17.)),
                                            )
                                            .tooltip("Toggle Dark / Light Theme (Ctrl+Shift+T)")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.toggle_theme(window, cx);
                                            })),
                                    )
                                    .when(
                                        controls_mode == TitleBarControlsMode::CustomEdge,
                                        |this| {
                                            let wc = window.window_controls();
                                            let is_max = window.is_maximized();
                                            let view_close = view.clone();
                                            this.child(
                                                EdgeWindowControls::new(
                                                    wc.minimize,
                                                    wc.maximize,
                                                    is_max,
                                                    move |window, cx| {
                                                        view_close.update(cx, |this, cx| {
                                                            this.capture_window_state(window);
                                                            this.flush_on_exit(cx);
                                                        });
                                                        window.remove_window();
                                                    },
                                                ),
                                            )
                                        },
                                    )
                                    .when(
                                        controls_mode != TitleBarControlsMode::CustomEdge,
                                        |this| this.pr_2(),
                                    ),
                            ),
                    ),
            )
            // 2. Main Split Workspace: Vault Sidebar + Tabbed Editor
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .when_some(sidebar_el, |this, sidebar| this.child(sidebar))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            // Tab Strip (no down arrow; middle click closes tab; double click empty space maximizes)
                            .child(
                                div()
                                    .w_full()
                                    .flex_shrink_0()
                                    .bg(theme.tab_bar)
                                    .px_3()
                                    .pt_1()
                                    .child(
                                        TabBar::new("editor-tabs")
                                            .folder()
                                            .menu(false)
                                            .max_width(px(220.))
                                            .track_scroll(&self.tab_scroll_handle)
                                            .selected_index(self.active_tab)
                                            .on_click(cx.listener(|this, ix: &usize, window, cx| {
                                                this.switch_to_tab(*ix, window, cx);
                                            }))
                                            .last_empty_space(
                                                div()
                                                    .id("tabbar-empty-space")
                                                    .flex_1()
                                                    .h(px(30.))
                                                    .on_click(|ev, window, _| {
                                                        if ev.click_count() == 2 {
                                                            window.zoom_window();
                                                        }
                                                    }),
                                            )
                                            .context_menu(move |ix, menu, _, cx| {
                                                let view_rename = view_ctx.clone();
                                                let view_close = view_ctx.clone();
                                                let view_close_others = view_ctx.clone();
                                                let view_save = view_ctx.clone();
                                                let path_opt = view_ctx
                                                    .read(cx)
                                                    .tabs
                                                    .get(ix)
                                                    .and_then(|t| t.file_path.clone());

                                                menu.item(PopupMenuItem::new("Rename").on_click(
                                                    move |_, window, cx| {
                                                        view_rename.update(cx, |this, cx| {
                                                            this.prompt_rename_tab(ix, window, cx);
                                                        });
                                                    },
                                                ))
                                                .item(PopupMenuItem::new("Save").on_click(
                                                    move |_, window, cx| {
                                                        view_save.update(cx, |this, cx| {
                                                            this.save_tab(
                                                                ix, false, false, window, cx,
                                                            );
                                                        });
                                                    },
                                                ))
                                                .when_some(path_opt, |menu, path| {
                                                    menu.item(
                                                        PopupMenuItem::new("Copy File Path")
                                                            .on_click(move |_, _, cx| {
                                                                cx.write_to_clipboard(
                                                                    ClipboardItem::new_string(
                                                                        path.display().to_string(),
                                                                    ),
                                                                );
                                                            }),
                                                    )
                                                })
                                                .separator()
                                                .item(PopupMenuItem::new("Close Tab").on_click(
                                                    move |_, window, cx| {
                                                        view_close.update(cx, |this, cx| {
                                                            this.request_close_tab(ix, window, cx);
                                                        });
                                                    },
                                                ))
                                                .item(
                                                    PopupMenuItem::new("Close Clean Other Tabs")
                                                        .on_click(move |_, window, cx| {
                                                            view_close_others.update(
                                                                cx,
                                                                |this, cx| {
                                                                    this.close_other_tabs(
                                                                        ix, window, cx,
                                                                    );
                                                                },
                                                            );
                                                        }),
                                                )
                                            })
                                            .children(self.tabs.iter().enumerate().map(|(ix, tab)| {
                                                let title = tab.display_label(
                                                    self.config.show_file_extensions,
                                                );
                                                let is_dirty = tab.dirty;
                                                Tab::new()
                                                    .cursor_pointer()
                                                    .label(title.clone())
                                                    .on_drag(
                                                        DraggedTab {
                                                            index: ix,
                                                            title: title.clone(),
                                                        },
                                                        |drag, _, _, cx| cx.new(|_| drag.clone()),
                                                    )
                                                    .drag_over::<DraggedTab>(|style, _, _, cx| {
                                                        style
                                                            .bg(cx.theme().secondary)
                                                            .border_l_2()
                                                            .border_color(cx.theme().primary)
                                                    })
                                                    .on_drop(cx.listener(
                                                        move |this,
                                                              dragged: &DraggedTab,
                                                              _,
                                                              cx| {
                                                            this.move_tab(dragged.index, ix, cx);
                                                        },
                                                    ))
                                                    .on_mouse_down(
                                                        MouseButton::Middle,
                                                        cx.listener(move |this, _, window, cx| {
                                                            cx.stop_propagation();
                                                            this.request_close_tab(ix, window, cx);
                                                        }),
                                                    )
                                                    .when(
                                                        self.config.show_tab_save_indicator
                                                            && is_dirty,
                                                        |t| {
                                                            t.prefix(
                                                                div()
                                                                    .size(px(7.))
                                                                    .rounded_full()
                                                                    .bg(theme.primary),
                                                            )
                                                        },
                                                    )
                                                    .suffix(
                                                        div()
                                                            .on_mouse_down(
                                                                MouseButton::Left,
                                                                |_, _, cx| cx.stop_propagation(),
                                                            )
                                                            .child(
                                                                Button::new(("tab-close", ix))
                                                                    .ghost()
                                                                    .xsmall()
                                                                    .cursor_pointer()
                                                                    .icon(
                                                                        Icon::new(IconName::Close)
                                                                            .size(px(13.)),
                                                                    )
                                                                    .on_click(cx.listener(
                                                                        move |this,
                                                                              _,
                                                                              window,
                                                                              cx| {
                                                                            this.request_close_tab(
                                                                                ix, window, cx,
                                                                            );
                                                                        },
                                                                    )),
                                                            ),
                                                    )
                                            }))
                                            .suffix(
                                                Button::new("add-tab-btn")
                                                    .ghost()
                                                    .small()
                                                    .cursor_pointer()
                                                    .icon(
                                                        Icon::new(IconName::Plus).size(px(16.)),
                                                    )
                                                    .tooltip("New Tab (Ctrl+N)")
                                                    .on_click(cx.listener(|this, _, window, cx| {
                                                        this.create_implicit_untitled_tab(
                                                            window, cx,
                                                        );
                                                        this.persist_session_snapshot(cx);
                                                    })),
                                            ),
                                    ),
                            )
                            // Editorial Writing Canvas + Obsidian-style Floating Corner Status Pill
                            .child(
                                div()
                                    .relative()
                                    .flex_1()
                                    .min_h_0()
                                    .w_full()
                                    .bg(theme.background)
                                    .rounded_br(radii.bottom_right)
                                    .when(!sidebar_open, |this| {
                                        this.rounded_bl(radii.bottom_left)
                                    })
                                    .overflow_hidden()
                                    .when_some(
                                        active_tab.map(|t| t.editor.clone()),
                                        |this, editor| {
                                            this.child(
                                                div()
                                                    .size_full()
                                                    .line_height(relative(1.5))
                                                    .font_family(editor_font.clone())
                                                    .text_size(px(self.config.font_size))
                                                    .text_color(theme.foreground)
                                                    .on_mouse_up(
                                                        MouseButton::Left,
                                                        cx.listener(|this, ev: &MouseUpEvent, _, cx| {
                                                            if ev.modifiers.control {
                                                                this.try_open_markdown_link_at_cursor(cx);
                                                            }
                                                        }),
                                                    )
                                                    .child(
                                                        BaseEditor::new(&editor)
                                                            .with_line_number_renderer(
                                                                GutterStyle::default(),
                                                            ),
                                                    ),
                                            )
                                        },
                                    )
                                    .when(bottom_fade_alpha > 0.0, |this| {
                                        this.child(
                                            div()
                                                .absolute()
                                                .bottom_0()
                                                .left_0()
                                                .right_0()
                                                .h(px(EDITOR_BOTTOM_FADE_HEIGHT))
                                                .rounded_br(radii.bottom_right)
                                                .when(!sidebar_open, |d| {
                                                    d.rounded_bl(radii.bottom_left)
                                                })
                                                .bg(linear_gradient(
                                                    180.,
                                                    linear_color_stop(
                                                        theme.background.opacity(0.0),
                                                        0.0,
                                                    ),
                                                    linear_color_stop(
                                                        theme
                                                            .background
                                                            .opacity(bottom_fade_alpha),
                                                        1.0,
                                                    ),
                                                )),
                                        )
                                    })
                                    .when_some(find_bar_el, |this, bar| this.child(bar))
                                    .when(self.config.show_status_bar_path, |this| {
                                        this.child(
                                            h_flex()
                                                .absolute()
                                                .bottom_0()
                                                .left_0()
                                                .max_w(px(460.))
                                                .gap_2()
                                                .items_center()
                                                .px_3()
                                                .py_1()
                                                .bg(theme.tab_bar)
                                                .border_t_1()
                                                .border_r_1()
                                                .border_color(theme.border)
                                                .rounded_tr(px(8.))
                                                .text_xs()
                                                .text_color(theme.muted_foreground)
                                                .child(
                                                    Label::new(active_path_label)
                                                        .text_xs()
                                                        .truncate(),
                                                )
                                                .when_some(self.status_hint.clone(), |this, hint| {
                                                    this.child(Label::new("·").text_xs()).child(
                                                        Label::new(hint)
                                                            .text_xs()
                                                            .flex_shrink_0()
                                                            .text_color(theme.foreground),
                                                    )
                                                }),
                                        )
                                    })
                                    .child(
                                        h_flex()
                                            .absolute()
                                            .bottom_0()
                                            .right_0()
                                            .gap_2p5()
                                            .items_center()
                                            .px_3()
                                            .py_1()
                                            .bg(theme.tab_bar)
                                            .border_t_1()
                                            .border_l_1()
                                            .border_color(theme.border)
                                            .rounded_tl(px(8.))
                                            .rounded_br(radii.bottom_right)
                                            .text_xs()
                                            .text_color(theme.muted_foreground)
                                            .child(
                                                Icon::from(LucideIcon::Pencil)
                                                    .size(px(12.))
                                                    .text_color(theme.muted_foreground),
                                            )
                                            .child(Label::new(format!("{} words", stats.words)))
                                            .child(Label::new(format!("{} chars", stats.chars)))
                                            .child(Label::new(format!(
                                                "Ln {}, Col {}",
                                                stats.cursor_line, stats.cursor_col
                                            )))
                                            .child(
                                                Icon::from(if self.config.auto_save {
                                                    LucideIcon::CircleCheck
                                                } else {
                                                    LucideIcon::Save
                                                })
                                                .size(px(12.))
                                                .text_color(if active_dirty {
                                                    theme.muted_foreground
                                                } else {
                                                    theme.primary
                                                }),
                                            ),
                                    ),
                            ),
                    ),
            )
            .into_any_element()
    }
}
