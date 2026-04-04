use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};
use arashi_core::ArashiManifest;
use eframe::egui::{
    self, Align, Color32, ComboBox, Context as EguiContext, Layout, RichText, ScrollArea, Stroke,
    TextEdit, Ui,
};
use hickory_resolver::config::{NameServerConfig, ResolveHosts, ResolverConfig};
use hickory_resolver::net::runtime::TokioRuntimeProvider;
use hickory_resolver::Resolver;
use reqwest::blocking::{Client, Response};
use reqwest::header::LOCATION;
use reqwest::Url;
use scraper::{Html, Selector};
use tokio::runtime::Builder as TokioRuntimeBuilder;

use crate::logic::{
    self, AgentIntent, ChatMode, LinkCollection, LinkItem, PageSnapshot, DNS_PROVIDER_NAME,
    SEARCH_ENGINE_NAME, SEARCH_HOME_URI, START_PAGE_URI,
};
use crate::memory::{self, core_memory_path, daily_memory_path};
use crate::profile::{
    append_note, load_profile, notes_path, profile_path, save_profile, UserProfile,
};
use crate::servo::{BrowserRuntime, ServoRuntime};
use crate::tasks::{self, ScheduledTask};

const SIDEBAR_WIDTH: f32 = 380.0;
const APP_TITLE: &str = "Arashi Browser";
const MAX_REDIRECTS: usize = 10;
const PROVIDERS: [&str; 6] = [
    "Local Assistant",
    "Ollama",
    "LM Studio",
    "OpenAI Compatible",
    "Anthropic",
    "Gemini",
];

#[derive(Debug, Clone, PartialEq, Eq)]
enum MessageKind {
    User,
    Assistant,
    System,
}

#[derive(Debug, Clone)]
struct ChatMessage {
    kind: MessageKind,
    title: String,
    body: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum SidebarTab {
    Chat,
    Details,
    Memory,
    Tasks,
}

#[derive(Debug, Clone)]
struct BrowserTab {
    id: u64,
    title: String,
}

#[derive(Debug, Clone)]
enum BrowserView {
    Start,
    Loading { target: String },
    Ready(DocumentView),
    Servo(ServoView),
    Error { target: String, message: String },
}

#[derive(Debug, Clone)]
struct DocumentView {
    snapshot: PageSnapshot,
    links: LinkCollection,
    blocked_links: usize,
    blocked_link_samples: Vec<String>,
}

#[derive(Debug, Clone)]
struct ServoView {
    target: String,
    runtime_path: Option<String>,
    message: String,
}

#[derive(Debug, Clone)]
struct FetchOutcome {
    request_id: u64,
    result: std::result::Result<DocumentView, String>,
}

pub fn launch(initial_url: Option<String>) -> Result<()> {
    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(APP_TITLE)
            .with_inner_size([1600.0, 980.0])
            .with_min_inner_size([1240.0, 820.0]),
        ..Default::default()
    };

    let initial_url = initial_url.map(|value| logic::normalize_navigation_target(&value));
    eframe::run_native(
        APP_TITLE,
        native_options,
        Box::new(move |_| Ok(Box::new(ArashiApp::new(initial_url.clone())))),
    )
    .map_err(|error| anyhow::anyhow!(error.to_string()))?;
    Ok(())
}

struct ArashiApp {
    manifest: ArashiManifest,
    runtime: BrowserRuntime,
    servo_runtime: ServoRuntime,
    provider: String,
    sidebar_tab: SidebarTab,
    chat_mode: ChatMode,
    address_input: String,
    chat_input: String,
    messages: Vec<ChatMessage>,
    profile: UserProfile,
    profile_status: String,
    browser_view: BrowserView,
    history: Vec<String>,
    history_index: usize,
    request_seq: u64,
    active_request: Option<u64>,
    blocked_navigation_count: usize,
    blocked_link_count: usize,
    last_blocked_target: Option<String>,
    memory_fact_input: String,
    memory_note_input: String,
    memory_status: String,
    tasks: Vec<ScheduledTask>,
    task_name_input: String,
    task_prompt_input: String,
    task_schedule_input: String,
    task_status: String,
    last_prompt_for_task: Option<String>,
    last_schedule_poll: Instant,
    fetch_tx: Sender<FetchOutcome>,
    fetch_rx: Receiver<FetchOutcome>,
    sidebar_open: bool,
    tabs: Vec<BrowserTab>,
    active_tab_id: u64,
    tab_seq: u64,
}

impl ArashiApp {
    fn new(initial_url: Option<String>) -> Self {
        let manifest = ArashiManifest::privacy_first();
        let profile = load_profile();
        let servo_runtime = ServoRuntime::detect();
        let (fetch_tx, fetch_rx) = mpsc::channel();
        let tasks = tasks::load_scheduled_tasks();

        let mut app = Self {
            manifest,
            runtime: if servo_runtime.available() {
                BrowserRuntime::Servo
            } else {
                BrowserRuntime::Reader
            },
            servo_runtime,
            provider: PROVIDERS[0].into(),
            sidebar_tab: SidebarTab::Chat,
            chat_mode: ChatMode::Chat,
            address_input: "arashi://start".into(),
            chat_input: String::new(),
            messages: Vec::new(),
            profile,
            profile_status: "Saved locally only. No sync, no telemetry.".into(),
            browser_view: BrowserView::Start,
            history: vec![START_PAGE_URI.into()],
            history_index: 0,
            request_seq: 0,
            active_request: None,
            blocked_navigation_count: 0,
            blocked_link_count: 0,
            last_blocked_target: None,
            memory_fact_input: String::new(),
            memory_note_input: String::new(),
            memory_status: "Core memory and daily notes stay on-device in plain markdown.".into(),
            sidebar_open: true,
            tabs: vec![BrowserTab {
                id: 1,
                title: "New Tab".into(),
            }],
            active_tab_id: 1,
            tab_seq: 1,
            tasks,
            task_name_input: String::new(),
            task_prompt_input: String::new(),
            task_schedule_input: "daily at 09:00".into(),
            task_status: "No scheduled tasks saved yet.".into(),
            last_prompt_for_task: None,
            last_schedule_poll: Instant::now(),
            fetch_tx,
            fetch_rx,
        };

        if !app.tasks.is_empty() {
            app.task_status = format!("Loaded {} scheduled task(s) from disk.", app.tasks.len());
        }

        if let Some(url) = initial_url {
            app.navigate_to(&url, true);
        }

        app
    }

    fn handle_async_updates(&mut self, ctx: &EguiContext) {
        while let Ok(outcome) = self.fetch_rx.try_recv() {
            if self.active_request != Some(outcome.request_id) {
                continue;
            }

            self.active_request = None;

            match outcome.result {
                Ok(document) => {
                    self.address_input = logic::display_uri(&document.snapshot.url);
                    if let Some(entry) = self.history.get_mut(self.history_index) {
                        *entry = document.snapshot.url.clone();
                    }
                    self.blocked_link_count = self
                        .blocked_link_count
                        .saturating_add(document.blocked_links);
                    self.browser_view = BrowserView::Ready(document);
                }
                Err(message) => {
                    let target = self.current_url();
                    self.browser_view = BrowserView::Error { target, message };
                }
            }

            ctx.request_repaint();
        }
    }

    fn navigate_to(&mut self, raw_target: &str, push_history: bool) {
        let target = logic::normalize_navigation_target(raw_target);
        self.address_input = logic::display_uri(&target);

        if push_history {
            self.history.truncate(self.history_index + 1);
            self.history.push(target.clone());
            self.history_index = self.history.len().saturating_sub(1);
        }

        if target == START_PAGE_URI {
            self.browser_view = BrowserView::Start;
            self.active_request = None;
            return;
        }

        let shield_decision = crate::shields::review_navigation(&target);
        if shield_decision.blocked {
            self.active_request = None;
            self.blocked_navigation_count = self.blocked_navigation_count.saturating_add(1);
            self.last_blocked_target = Some(target.clone());
            self.browser_view = BrowserView::Error {
                target,
                message: shield_decision.message,
            };
            return;
        }

        if self.runtime == BrowserRuntime::Servo {
            self.active_request = None;
            match self.servo_runtime.launch(&target) {
                Ok(()) => {
                    self.browser_view = BrowserView::Servo(ServoView {
                        target: target.clone(),
                        runtime_path: self
                            .servo_runtime
                            .executable
                            .as_ref()
                            .map(|path| path.display().to_string()),
                        message: "Servo now owns the page window. Arashi keeps the BrowserOS-style assistant deck, local memory, scheduled tasks, and privacy controls in this shell.".into(),
                    });
                }
                Err(error) => {
                    self.browser_view = BrowserView::Error {
                        target,
                        message: error.to_string(),
                    };
                }
            }
            return;
        }

        self.request_seq = self.request_seq.saturating_add(1);
        let request_id = self.request_seq;
        self.active_request = Some(request_id);
        self.browser_view = BrowserView::Loading {
            target: target.clone(),
        };

        let tx = self.fetch_tx.clone();
        thread::spawn(move || {
            let result = fetch_document(&target).map_err(|error| error.to_string());
            let _ = tx.send(FetchOutcome { request_id, result });
        });
    }

    fn can_go_back(&self) -> bool {
        self.history_index > 0
    }

    fn can_go_forward(&self) -> bool {
        self.history_index + 1 < self.history.len()
    }

    fn go_back(&mut self) {
        if self.can_go_back() {
            self.history_index -= 1;
            let target = self.history[self.history_index].clone();
            self.navigate_to(&target, false);
        }
    }

    fn go_forward(&mut self) {
        if self.can_go_forward() {
            self.history_index += 1;
            let target = self.history[self.history_index].clone();
            self.navigate_to(&target, false);
        }
    }

    fn reload(&mut self) {
        let current = self.current_url();
        self.navigate_to(&current, false);
    }

    fn open_home(&mut self) {
        self.navigate_to("arashi://start", true);
    }

    fn current_url(&self) -> String {
        match &self.browser_view {
            BrowserView::Start => START_PAGE_URI.into(),
            BrowserView::Loading { target } => target.clone(),
            BrowserView::Ready(document) => document.snapshot.url.clone(),
            BrowserView::Servo(view) => view.target.clone(),
            BrowserView::Error { target, .. } => target.clone(),
        }
    }

    fn current_snapshot(&self) -> Option<PageSnapshot> {
        match &self.browser_view {
            BrowserView::Start => Some(PageSnapshot {
                title: APP_TITLE.into(),
                url: "arashi://start".into(),
                body: "Arashi Browser is a privacy-first Rust desktop shell with a BrowserOS-inspired assistant deck, DuckDuckGo as the default search surface, OpenDNS-backed reader fetches, and local-only profile and note storage.".into(),
                headings: vec![
                    "DuckDuckGo default search".into(),
                    "OpenDNS-backed reader fetch".into(),
                    "BrowserOS-style assistant deck with memory and tasks".into(),
                ],
            }),
            BrowserView::Ready(document) => Some(document.snapshot.clone()),
            BrowserView::Loading { .. } | BrowserView::Servo(_) | BrowserView::Error { .. } => {
                None
            }
        }
    }

    fn current_links(&self) -> Option<LinkCollection> {
        match &self.browser_view {
            BrowserView::Ready(document) => Some(document.links.clone()),
            _ => None,
        }
    }

    fn push_message(
        &mut self,
        kind: MessageKind,
        title: impl Into<String>,
        body: impl Into<String>,
    ) {
        self.messages.push(ChatMessage {
            kind,
            title: title.into(),
            body: body.into(),
        });
    }

    fn clear_conversation(&mut self) {
        self.messages.clear();
        self.chat_input.clear();
    }

    fn submit_chat(&mut self) {
        let prompt = self.chat_input.trim().to_string();
        if prompt.is_empty() {
            return;
        }

        self.push_message(MessageKind::User, "You", prompt.clone());
        self.last_prompt_for_task = Some(prompt.clone());
        self.chat_input.clear();

        let intent = logic::classify_prompt(&prompt, self.chat_mode);
        match intent {
            AgentIntent::Navigate(target) => {
                let normalized = logic::normalize_navigation_target(&target);
                self.navigate_to(&normalized, true);
                self.push_message(
                    MessageKind::Assistant,
                    "Arashi",
                    format!("Navigating to {}", logic::display_uri(&normalized)),
                );
            }
            AgentIntent::Back => {
                self.go_back();
                self.push_message(MessageKind::System, "Navigation", "Moved back one page.");
            }
            AgentIntent::Forward => {
                self.go_forward();
                self.push_message(MessageKind::System, "Navigation", "Moved forward one page.");
            }
            AgentIntent::Reload => {
                self.reload();
                self.push_message(
                    MessageKind::System,
                    "Navigation",
                    "Reloaded the current page.",
                );
            }
            AgentIntent::SummarizePage => {
                if let Some(snapshot) = self.current_snapshot() {
                    self.push_message(
                        MessageKind::Assistant,
                        "Arashi",
                        logic::summarize_page(&snapshot),
                    );
                } else {
                    self.push_message(
                        MessageKind::System,
                        "Arashi",
                        "Load a page first and then ask for a summary.",
                    );
                }
            }
            AgentIntent::ShowTopics => {
                if let Some(snapshot) = self.current_snapshot() {
                    self.push_message(
                        MessageKind::Assistant,
                        "Arashi",
                        logic::page_topics(&snapshot),
                    );
                } else {
                    self.push_message(
                        MessageKind::System,
                        "Arashi",
                        "Load a page first and then ask about topics.",
                    );
                }
            }
            AgentIntent::ExtractLinks => {
                if let Some(links) = self.current_links() {
                    self.push_message(
                        MessageKind::Assistant,
                        "Arashi",
                        logic::summarize_links(&links),
                    );
                } else {
                    self.push_message(
                        MessageKind::System,
                        "Arashi",
                        "No extracted links are available for the current view yet.",
                    );
                }
            }
            AgentIntent::SaveNote => {
                if let Some(snapshot) = self.current_snapshot() {
                    match append_note(&logic::note_markdown(&snapshot)) {
                        Ok(path) => self.push_message(
                            MessageKind::Assistant,
                            "Arashi",
                            format!("Saved a local note to {}", path.display()),
                        ),
                        Err(error) => {
                            self.push_message(MessageKind::System, "Save failed", error.to_string())
                        }
                    }
                } else {
                    self.push_message(
                        MessageKind::System,
                        "Arashi",
                        "There is no page snapshot to save yet.",
                    );
                }
            }
            AgentIntent::ShowProfile => {
                self.sidebar_tab = SidebarTab::Details;
                self.push_message(
                    MessageKind::Assistant,
                    "Arashi",
                    "Opened the Details tab. Update your name, role, company, and notes there.",
                );
            }
            AgentIntent::ShowMemory => {
                self.sidebar_tab = SidebarTab::Memory;
                self.push_message(
                    MessageKind::Assistant,
                    "Arashi",
                    "Opened the Memory tab so you can inspect or edit local memory files.",
                );
            }
            AgentIntent::Remember(fact) => {
                self.store_memory_fact(&fact);
            }
            AgentIntent::RecallMemory(query) => {
                self.sidebar_tab = SidebarTab::Memory;
                self.push_message(
                    MessageKind::Assistant,
                    "Arashi",
                    memory::search(&query, 6).summary(),
                );
            }
            AgentIntent::ShowTasks => {
                self.sidebar_tab = SidebarTab::Tasks;
                self.push_message(
                    MessageKind::Assistant,
                    "Arashi",
                    "Opened the Tasks tab. You can create, run, and review scheduled agent tasks there.",
                );
            }
            AgentIntent::ScheduleTask(raw_prompt) => match self.schedule_prompt(&raw_prompt) {
                Ok(name) => {
                    self.sidebar_tab = SidebarTab::Tasks;
                    self.push_message(
                        MessageKind::Assistant,
                        "Arashi",
                        format!("Scheduled '{}' locally. Open the Tasks tab to review the saved schedule and run history.", name),
                    );
                }
                Err(error) => {
                    self.push_message(MessageKind::System, "Schedule failed", error.to_string());
                }
            },
            AgentIntent::ExplainPrivacy => {
                self.push_message(
                    MessageKind::Assistant,
                    "Arashi",
                    logic::privacy_response(&self.manifest),
                );
            }
            AgentIntent::AutomationRequest(request) => {
                self.push_message(
                    MessageKind::Assistant,
                    "Arashi",
                    format!(
                        "This build supports navigation, summaries, links, profile capture, and local notes. Full click or form automation for \"{}\" is not wired into the reader engine yet.",
                        request
                    ),
                );
            }
            AgentIntent::AnswerFromPage(question) => {
                if let Some(snapshot) = self.current_snapshot() {
                    self.push_message(
                        MessageKind::Assistant,
                        "Arashi",
                        logic::answer_from_page(&question, &snapshot, &self.profile),
                    );
                } else {
                    self.push_message(
                        MessageKind::Assistant,
                        "Arashi",
                        logic::help_message(self.chat_mode),
                    );
                }
            }
            AgentIntent::Help => {
                self.push_message(
                    MessageKind::Assistant,
                    "Arashi",
                    logic::help_message(self.chat_mode),
                );
            }
        }

        if logic::should_offer_schedule_nudge(&prompt, self.chat_mode) {
            self.task_prompt_input = prompt.clone();
            self.task_name_input = tasks::derive_task_name(&prompt);
            self.push_message(
                MessageKind::System,
                "Schedule suggestion",
                "This looks repeatable. Open the Tasks tab to save it as a local scheduled task.",
            );
        }
    }

    fn set_provider(&mut self, provider: &str) {
        if self.provider != provider {
            self.provider = provider.to_string();
            self.push_message(
                MessageKind::System,
                "Provider",
                format!(
                    "Active provider set to {}. This build stays local-first unless you wire a remote backend yourself.",
                    self.provider
                ),
            );
        }
    }

    fn set_runtime(&mut self, runtime: BrowserRuntime) {
        if self.runtime != runtime {
            self.runtime = runtime;
            self.push_message(
                MessageKind::System,
                "Runtime",
                match runtime {
                    BrowserRuntime::Reader => {
                        "Switched to Arashi reader mode for local extraction and summaries.".into()
                    }
                    BrowserRuntime::Servo => format!(
                        "Switched to Servo runtime handoff. {}",
                        self.servo_runtime.status
                    ),
                },
            );
        }
    }

    fn runtime_label(&self) -> &'static str {
        match self.runtime {
            BrowserRuntime::Reader => "Reader mode",
            BrowserRuntime::Servo => "Servo runtime",
        }
    }

    fn store_memory_fact(&mut self, fact: &str) {
        match memory::append_core_fact(fact) {
            Ok(path) => {
                self.memory_status = format!("Saved core memory to {}", path.display());
                self.push_message(
                    MessageKind::Assistant,
                    "Arashi",
                    format!("Stored that memory locally in {}.", path.display()),
                );
            }
            Err(error) => {
                self.memory_status = format!("Memory save failed: {error:#}");
                self.push_message(MessageKind::System, "Memory", error.to_string());
            }
        }
    }

    fn store_daily_note(&mut self, note: &str) {
        match memory::append_daily_note(note) {
            Ok(path) => {
                self.memory_status = format!("Saved daily note to {}", path.display());
            }
            Err(error) => {
                self.memory_status = format!("Daily note save failed: {error:#}");
            }
        }
    }

    fn persist_tasks(&mut self) {
        match tasks::save_scheduled_tasks(&self.tasks) {
            Ok(path) => {
                self.task_status = format!("Saved scheduled tasks to {}", path.display());
            }
            Err(error) => {
                self.task_status = format!("Task save failed: {error:#}");
            }
        }
    }

    fn schedule_prompt(&mut self, prompt: &str) -> Result<String> {
        let schedule = tasks::parse_schedule_text(prompt)
            .with_context(|| format!("could not infer a schedule from '{prompt}'"))?;
        let name = tasks::derive_task_name(prompt);
        self.tasks.push(tasks::create_task(&name, prompt, schedule));
        self.task_name_input = name.clone();
        self.task_prompt_input = prompt.to_string();
        self.persist_tasks();
        Ok(name)
    }

    fn build_task_summary(&self, prompt: &str) -> String {
        let plan = self.manifest.agent.plan_for_goal(prompt);
        let page_context = self
            .current_snapshot()
            .map(|snapshot| logic::summarize_page(&snapshot))
            .unwrap_or_else(|| {
                format!(
                    "No reader snapshot is available right now because {} is active.",
                    self.runtime_label()
                )
            });
        let memory_context = memory::search(prompt, 4).summary();

        format!(
            "Goal\n{}\n\nExecution plan\nMode: {:?}\nCapabilities: {}\n\nPage context\n{}\n\nMemory context\n{}",
            prompt,
            plan.execution_mode,
            plan.required_capabilities.join(", "),
            page_context,
            memory_context,
        )
    }

    fn run_task(&mut self, index: usize, automatic: bool) {
        if index >= self.tasks.len() {
            return;
        }

        let prompt = self.tasks[index].prompt.clone();
        let summary = self.build_task_summary(&prompt);
        tasks::record_run(&mut self.tasks[index], "completed", &summary);
        let task_name = self.tasks[index].name.clone();
        self.persist_tasks();
        self.push_message(
            MessageKind::System,
            if automatic {
                "Scheduled task"
            } else {
                "Task run"
            },
            if automatic {
                format!(
                    "Ran '{}' automatically. Review the saved output in the Tasks tab.",
                    task_name
                )
            } else {
                format!(
                    "Ran '{}' and saved the result to local task history.",
                    task_name
                )
            },
        );
    }

    fn poll_due_tasks(&mut self) {
        if self.last_schedule_poll.elapsed() < Duration::from_secs(30) {
            return;
        }

        self.last_schedule_poll = Instant::now();
        let due_indices = self
            .tasks
            .iter()
            .enumerate()
            .filter_map(|(index, task)| tasks::is_due(task).then_some(index))
            .collect::<Vec<_>>();

        for index in due_indices {
            self.run_task(index, true);
        }
    }

    fn save_profile_details(&mut self) {
        match save_profile(&self.profile) {
            Ok(path) => {
                self.profile_status = format!("Saved profile to {}", path.display());
                if let Err(error) = memory::remember_profile(&self.profile) {
                    self.profile_status = format!(
                        "Saved profile to {} but could not update memory: {error:#}",
                        path.display()
                    );
                }
                self.push_message(
                    MessageKind::System,
                    "Profile",
                    format!("Saved details for {}.", self.profile.summary_line()),
                );
            }
            Err(error) => {
                self.profile_status = format!("Save failed: {error:#}");
            }
        }
    }
}

impl eframe::App for ArashiApp {
    fn update(&mut self, ctx: &EguiContext, _frame: &mut eframe::Frame) {
        apply_visuals(ctx);
        self.handle_async_updates(ctx);
        self.poll_due_tasks();

        // Update active tab title from current page
        if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == self.active_tab_id) {
            tab.title = match &self.browser_view {
                BrowserView::Start => "New Tab".into(),
                BrowserView::Loading { .. } => "Loading...".into(),
                BrowserView::Ready(doc) => {
                    let t = &doc.snapshot.title;
                    if t.len() > 24 { format!("{}...", &t[..24]) } else { t.clone() }
                }
                BrowserView::Servo(_) => "Servo".into(),
                BrowserView::Error { .. } => "Error".into(),
            };
        }

        // Tab bar
        egui::TopBottomPanel::top("tab_bar")
            .resizable(false)
            .frame(egui::Frame::NONE.fill(deep_navy()).inner_margin(egui::Margin { left: 8, right: 8, top: 4, bottom: 0 }))
            .show(ctx, |ui| {
                self.render_tab_bar(ui);
            });

        // Compact toolbar
        egui::TopBottomPanel::top("toolbar")
            .resizable(false)
            .frame(egui::Frame::NONE.fill(warm_shell()).inner_margin(egui::Margin::symmetric(10, 6)))
            .show(ctx, |ui| {
                self.render_toolbar(ui);
            });

        // Toggleable sidebar
        if self.sidebar_open {
            egui::SidePanel::right("assistant_panel")
                .resizable(true)
                .default_width(SIDEBAR_WIDTH)
                .frame(egui::Frame::NONE.fill(shell()).inner_margin(egui::Margin::same(8)))
                .show(ctx, |ui| {
                    self.render_assistant_panel(ui);
                });
        }

        // Main content
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(shell()).inner_margin(egui::Margin::same(12)))
            .show(ctx, |ui| {
                self.render_browser_view(ui);
            });
    }
}

impl ArashiApp {
    fn render_tab_bar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;

            let tab_ids: Vec<(u64, String)> = self
                .tabs
                .iter()
                .map(|t| (t.id, t.title.clone()))
                .collect();

            let mut close_tab = None;

            for (id, title) in &tab_ids {
                let active = *id == self.active_tab_id;
                let fill = if active { warm_shell() } else { Color32::TRANSPARENT };
                let text_color = if active { ink() } else { muted() };

                let resp = egui::Frame::NONE
                    .fill(fill)
                    .corner_radius(egui::CornerRadius { nw: 6, ne: 6, sw: 0, se: 0 })
                    .inner_margin(egui::Margin::symmetric(12, 5))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            if ui
                                .add(
                                    egui::Label::new(
                                        RichText::new(title).color(text_color).size(12.0),
                                    )
                                    .sense(egui::Sense::click()),
                                )
                                .clicked()
                            {
                                self.active_tab_id = *id;
                            }
                            if self.tabs.len() > 1 {
                                if ui
                                    .add(
                                        egui::Label::new(
                                            RichText::new("\u{00D7}").color(muted()).size(13.0),
                                        )
                                        .sense(egui::Sense::click()),
                                    )
                                    .clicked()
                                {
                                    close_tab = Some(*id);
                                }
                            }
                        });
                    });

                if resp.response.hovered() && !active {
                    ui.painter().rect_filled(
                        resp.response.rect,
                        egui::CornerRadius { nw: 6, ne: 6, sw: 0, se: 0 },
                        Color32::from_rgba_premultiplied(255, 255, 255, 8),
                    );
                }
            }

            if let Some(id) = close_tab {
                self.tabs.retain(|t| t.id != id);
                if self.active_tab_id == id {
                    self.active_tab_id = self.tabs.last().map(|t| t.id).unwrap_or(1);
                    self.open_home();
                }
            }

            if ui
                .add(
                    egui::Button::new(RichText::new("+").size(14.0).color(muted()))
                        .fill(Color32::TRANSPARENT)
                        .corner_radius(egui::CornerRadius::same(4)),
                )
                .clicked()
            {
                self.tab_seq += 1;
                self.tabs.push(BrowserTab {
                    id: self.tab_seq,
                    title: "New Tab".into(),
                });
                self.active_tab_id = self.tab_seq;
                self.open_home();
            }

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new("Arashi").size(13.0).strong().color(ember()));
            });
        });
    }

    fn render_toolbar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;

            if ui
                .add_enabled(self.can_go_back(), nav_button("\u{2190}"))
                .clicked()
            {
                self.go_back();
            }
            if ui
                .add_enabled(self.can_go_forward(), nav_button("\u{2192}"))
                .clicked()
            {
                self.go_forward();
            }
            if ui.add(nav_button("\u{21BB}")).clicked() {
                self.reload();
            }
            if ui.add(nav_button("\u{2302}")).clicked() {
                self.open_home();
            }

            ui.add_space(4.0);

            let is_https = self.current_url().starts_with("https://");
            let lock_icon = if is_https { "\u{1F512} " } else { "" };

            let address = ui.add_sized(
                [ui.available_width() - 200.0, 30.0],
                TextEdit::singleline(&mut self.address_input)
                    .font(egui::TextStyle::Body)
                    .hint_text(format!("{}Search DuckDuckGo or enter address", lock_icon)),
            );
            if address.lost_focus()
                && ui.input(|input| input.key_pressed(egui::Key::Enter))
            {
                let target = self.address_input.clone();
                self.navigate_to(&target, true);
            }

            let blocked = self.blocked_navigation_count + self.blocked_link_count;
            let shield_label = format!("\u{1F6E1} {}", blocked);
            badge(ui, &shield_label, mist_green(), forest());

            ComboBox::from_id_salt("runtime_picker")
                .selected_text(if self.runtime == BrowserRuntime::Reader { "\u{1F4D6}" } else { "\u{2699}" })
                .width(40.0)
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_label(self.runtime == BrowserRuntime::Reader, "Reader mode")
                        .clicked()
                    {
                        self.set_runtime(BrowserRuntime::Reader);
                    }
                    ui.add_enabled_ui(self.servo_runtime.available(), |ui| {
                        if ui
                            .selectable_label(self.runtime == BrowserRuntime::Servo, "Servo runtime")
                            .clicked()
                        {
                            self.set_runtime(BrowserRuntime::Servo);
                        }
                    });
                });

            if ui.add(icon_toggle("\u{2630}", self.sidebar_open)).clicked() {
                self.sidebar_open = !self.sidebar_open;
            }
        });
    }

    fn render_assistant_panel(&mut self, ui: &mut Ui) {
        card_frame(ui, deep_navy(), |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Assistant")
                        .size(16.0)
                        .strong()
                        .color(Color32::WHITE),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let current_provider = self.provider.clone();
                    ComboBox::from_id_salt("provider_picker")
                        .selected_text(current_provider)
                        .width(130.0)
                        .show_ui(ui, |ui| {
                            for provider in PROVIDERS {
                                if ui
                                    .selectable_label(self.provider == provider, provider)
                                    .clicked()
                                {
                                    self.set_provider(provider);
                                }
                            }
                        });
                    if ui.add(soft_action("Clear", false)).clicked() {
                        self.clear_conversation();
                    }
                });
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui
                    .add(tab_action("Chat", self.chat_mode == ChatMode::Chat, true))
                    .clicked()
                {
                    self.chat_mode = ChatMode::Chat;
                }
                if ui
                    .add(tab_action("Agent", self.chat_mode == ChatMode::Agent, true))
                    .clicked()
                {
                    self.chat_mode = ChatMode::Agent;
                }
            });
        });

        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if ui
                .add(tab_action("Chat", self.sidebar_tab == SidebarTab::Chat, false))
                .clicked()
            {
                self.sidebar_tab = SidebarTab::Chat;
            }
            if ui
                .add(tab_action("Details", self.sidebar_tab == SidebarTab::Details, false))
                .clicked()
            {
                self.sidebar_tab = SidebarTab::Details;
            }
            if ui
                .add(tab_action("Memory", self.sidebar_tab == SidebarTab::Memory, false))
                .clicked()
            {
                self.sidebar_tab = SidebarTab::Memory;
            }
            if ui
                .add(tab_action("Tasks", self.sidebar_tab == SidebarTab::Tasks, false))
                .clicked()
            {
                self.sidebar_tab = SidebarTab::Tasks;
            }
        });

        ui.add_space(6.0);
        match self.sidebar_tab {
            SidebarTab::Chat => self.render_chat_panel(ui),
            SidebarTab::Details => self.render_details_panel(ui),
            SidebarTab::Memory => self.render_memory_panel(ui),
            SidebarTab::Tasks => self.render_tasks_panel(ui),
        }
    }

    fn render_chat_panel(&mut self, ui: &mut Ui) {
        ScrollArea::vertical()
            .id_salt("messages_scroll")
            .stick_to_bottom(true)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if self.messages.is_empty() {
                    card_frame(ui, warm_shell(), |ui| {
                        ui.label(
                            RichText::new(if self.chat_mode == ChatMode::Chat {
                                "Ask about the page"
                            } else {
                                "Delegate the browser shell"
                            })
                            .size(20.0)
                            .strong(),
                        );
                        ui.label(
                            RichText::new(if self.chat_mode == ChatMode::Chat {
                                "Summaries, topics, and page-aware answers stay local by default."
                            } else {
                                "Navigation, local memory, scheduled tasks, privacy checks, and quick profile workflows are wired in now."
                            })
                            .color(muted()),
                        );
                        ui.add_space(10.0);

                        for (label, prompt) in logic::suggestions(self.chat_mode) {
                            if ui.add(soft_action(label, false)).clicked() {
                                self.chat_input = prompt.to_string();
                                self.submit_chat();
                            }
                        }
                    });
                } else {
                    for message in &self.messages {
                        render_message(ui, message);
                        ui.add_space(8.0);
                    }
                }
            });

        ui.add_space(10.0);
        card_frame(ui, warm_shell(), |ui| {
            ui.label(RichText::new("Prompt composer").strong());
            ui.label(
                RichText::new(
                    "Use commands like summarize, remember, show tasks, save note, or open example.com.",
                )
                .color(muted()),
            );
            ui.add_space(6.0);
            ui.add(
                TextEdit::multiline(&mut self.chat_input)
                    .desired_rows(4)
                    .hint_text(
                        "Ask Arashi to summarize, navigate, explain privacy, or save a note.",
                    ),
            );
            ui.add_space(8.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.add(primary_action("Send")).clicked() {
                    self.submit_chat();
                }
            });
        });
    }

    fn render_details_panel(&mut self, ui: &mut Ui) {
        let profile_file = profile_path();
        let notes_file = notes_path();

        card_frame(ui, warm_shell(), |ui| {
            ui.label(RichText::new("Local profile").size(20.0).strong());
            ui.label(
                RichText::new(
                    "Everything here stays on-device and feeds only the local assistant response layer.",
                )
                .color(muted()),
            );
            ui.add_space(8.0);
            ui.label(RichText::new("Profile file").strong().color(ink()));
            ui.monospace(profile_file.display().to_string());
            ui.add_space(4.0);
            ui.label(RichText::new("Notes file").strong().color(ink()));
            ui.monospace(notes_file.display().to_string());
        });

        ui.add_space(10.0);
        card_frame(ui, warm_shell(), |ui| {
            ui.label(
                RichText::new("Tell Arashi about yourself")
                    .size(20.0)
                    .strong(),
            );
            ui.label(
                RichText::new("This personalizes side-panel answers without adding cloud sync.")
                    .color(muted()),
            );
            ui.add_space(8.0);
            ui.label(RichText::new("Name").strong());
            ui.add(
                TextEdit::singleline(&mut self.profile.name).hint_text("What should we call you?"),
            );
            ui.label(RichText::new("Role").strong());
            ui.add(TextEdit::singleline(&mut self.profile.role).hint_text("Software Engineer"));
            ui.label(RichText::new("Company").strong());
            ui.add(TextEdit::singleline(&mut self.profile.company).hint_text("Projecteo"));
            ui.label(RichText::new("About").strong());
            ui.add(
                TextEdit::multiline(&mut self.profile.description)
                    .desired_rows(6)
                    .hint_text("What should Arashi know about your work?"),
            );
            ui.add_space(8.0);
            if ui.add(primary_action("Save details")).clicked() {
                self.save_profile_details();
            }
            ui.add_space(6.0);
            ui.label(RichText::new(&self.profile_status).color(muted()));
        });
    }

    fn render_memory_panel(&mut self, ui: &mut Ui) {
        let core_file = core_memory_path();
        let daily_file = daily_memory_path();
        let core_facts = memory::load_core_facts();
        let recent_notes = memory::load_recent_daily_notes(8);

        card_frame(ui, warm_shell(), |ui| {
            ui.label(RichText::new("Local memory").size(20.0).strong());
            ui.label(
                RichText::new(
                    "BrowserOS-style core memory and daily notes, stored only on this machine as markdown.",
                )
                .color(muted()),
            );
            ui.add_space(8.0);
            ui.label(RichText::new("Core file").strong().color(ink()));
            ui.monospace(core_file.display().to_string());
            ui.add_space(4.0);
            ui.label(RichText::new("Today file").strong().color(ink()));
            ui.monospace(daily_file.display().to_string());
        });

        ui.add_space(10.0);
        card_frame(ui, warm_shell(), |ui| {
            ui.label(RichText::new("Write memory").size(20.0).strong());
            ui.label(
                RichText::new(
                    "Core facts persist. Daily notes capture short-lived context for this machine.",
                )
                .color(muted()),
            );
            ui.add_space(8.0);
            ui.label(RichText::new("Core fact").strong());
            ui.add(
                TextEdit::singleline(&mut self.memory_fact_input)
                    .hint_text("Arashi should remember that I work on Projecteo"),
            );
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.add(primary_action("Save core fact")).clicked() {
                    let fact = self.memory_fact_input.clone();
                    self.store_memory_fact(&fact);
                    self.memory_fact_input.clear();
                }
                if ui.add(soft_action("Recall memory", false)).clicked() {
                    self.push_message(
                        MessageKind::Assistant,
                        "Arashi",
                        memory::search("", 6).summary(),
                    );
                }
            });
            ui.add_space(8.0);
            ui.label(RichText::new("Daily note").strong());
            ui.add(
                TextEdit::multiline(&mut self.memory_note_input)
                    .desired_rows(4)
                    .hint_text("Captured a key decision about the browser shell today"),
            );
            ui.add_space(6.0);
            if ui.add(soft_action("Save daily note", false)).clicked() {
                let note = self.memory_note_input.clone();
                self.store_daily_note(&note);
                self.memory_note_input.clear();
            }
            ui.add_space(6.0);
            ui.label(RichText::new(&self.memory_status).color(muted()));
        });

        ui.add_space(10.0);
        ui.columns(2, |columns| {
            card_frame(&mut columns[0], warm_shell(), |ui| {
                ui.label(RichText::new("Core facts").size(18.0).strong());
                ui.add_space(8.0);
                ScrollArea::vertical().max_height(280.0).show(ui, |ui| {
                    if core_facts.is_empty() {
                        ui.label(RichText::new("No core facts saved yet.").color(muted()));
                    } else {
                        for fact in &core_facts {
                            ui.label(RichText::new(format!("- {fact}")).color(ink()));
                        }
                    }
                });
            });

            card_frame(&mut columns[1], warm_shell(), |ui| {
                ui.label(RichText::new("Recent daily notes").size(18.0).strong());
                ui.add_space(8.0);
                ScrollArea::vertical().max_height(280.0).show(ui, |ui| {
                    if recent_notes.is_empty() {
                        ui.label(RichText::new("No daily notes captured yet.").color(muted()));
                    } else {
                        for note in &recent_notes {
                            ui.label(RichText::new(format!("- {note}")).color(ink()));
                        }
                    }
                });
            });
        });
    }

    fn render_tasks_panel(&mut self, ui: &mut Ui) {
        let tasks_file = tasks::tasks_path();

        card_frame(ui, warm_shell(), |ui| {
            ui.label(RichText::new("Scheduled tasks").size(20.0).strong());
            ui.label(
                RichText::new(
                    "BrowserOS-inspired local tasks with saved run history. Tasks execute on this machine and keep only local artifacts.",
                )
                .color(muted()),
            );
            ui.add_space(8.0);
            ui.label(RichText::new("Tasks file").strong().color(ink()));
            ui.monospace(tasks_file.display().to_string());
        });

        ui.add_space(10.0);
        card_frame(ui, warm_shell(), |ui| {
            ui.label(RichText::new("Create a task").size(20.0).strong());
            ui.label(
                RichText::new(
                    "Use schedules like 'daily at 8am', 'every 2 hours', or 'every 15 minutes'.",
                )
                .color(muted()),
            );
            ui.add_space(8.0);
            ui.label(RichText::new("Name").strong());
            ui.add(
                TextEdit::singleline(&mut self.task_name_input).hint_text("Morning research brief"),
            );
            ui.label(RichText::new("Prompt").strong());
            ui.add(
                TextEdit::multiline(&mut self.task_prompt_input)
                    .desired_rows(4)
                    .hint_text("Research this page and summarize changes"),
            );
            ui.label(RichText::new("Schedule").strong());
            ui.add(TextEdit::singleline(&mut self.task_schedule_input).hint_text("daily at 09:00"));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.add(primary_action("Save task")).clicked() {
                    let name = if self.task_name_input.trim().is_empty() {
                        tasks::derive_task_name(&self.task_prompt_input)
                    } else {
                        self.task_name_input.trim().to_string()
                    };
                    match tasks::parse_schedule_text(&self.task_schedule_input) {
                        Some(schedule) => {
                            self.tasks.push(tasks::create_task(
                                &name,
                                &self.task_prompt_input,
                                schedule,
                            ));
                            self.persist_tasks();
                            self.task_status = format!("Saved '{}' locally.", name);
                        }
                        None => {
                            self.task_status = format!(
                                "Could not parse schedule '{}'. Try phrases like 'daily at 8am' or 'every 2 hours'.",
                                self.task_schedule_input
                            );
                        }
                    }
                }
                if ui.add(soft_action("Use last prompt", false)).clicked() {
                    if let Some(prompt) = &self.last_prompt_for_task {
                        self.task_prompt_input = prompt.clone();
                        self.task_name_input = tasks::derive_task_name(prompt);
                    }
                }
            });
            ui.add_space(6.0);
            ui.label(RichText::new(&self.task_status).color(muted()));
        });

        ui.add_space(10.0);
        ScrollArea::vertical().show(ui, |ui| {
            if self.tasks.is_empty() {
                card_frame(ui, warm_shell(), |ui| {
                    ui.label(RichText::new("No scheduled tasks yet.").strong());
                    ui.label(
                        RichText::new(
                            "Create one from the form above or ask the agent to 'schedule this to run daily at 8am'.",
                        )
                        .color(muted()),
                    );
                });
            } else {
                let mut run_now = None;
                let mut delete_task = None;
                let mut tasks_dirty = false;

                for index in 0..self.tasks.len() {
                    card_frame(ui, warm_shell(), |ui| {
                        let task = &mut self.tasks[index];
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&task.name).size(18.0).strong());
                            if ui.checkbox(&mut task.enabled, "Enabled").changed() {
                                tasks::refresh_next_run(task);
                                tasks_dirty = true;
                            }
                        });
                        ui.label(RichText::new(&task.prompt).color(muted()));
                        ui.add_space(6.0);
                        status_row(ui, "Schedule", &task.schedule.label());
                        status_row(ui, "Next run", &task.next_run_label());
                        status_row(
                            ui,
                            "Last run",
                            task.last_run_at
                                .as_deref()
                                .unwrap_or("Not run yet"),
                        );
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            if ui.add(soft_action("Run now", false)).clicked() {
                                run_now = Some(index);
                            }
                            if ui.add(soft_action("Delete", false)).clicked() {
                                delete_task = Some(index);
                            }
                        });

                        if let Some(last_run) = task.runs.first() {
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new(format!(
                                    "Latest run: {} | {}",
                                    last_run.ran_at, last_run.status
                                ))
                                .small()
                                .strong(),
                            );
                            ui.label(
                                RichText::new(compact_preview(&last_run.summary, 180))
                                    .small()
                                    .color(muted()),
                            );
                        }
                    });
                    ui.add_space(8.0);
                }

                if tasks_dirty {
                    self.persist_tasks();
                }
                if let Some(index) = run_now {
                    self.run_task(index, false);
                }
                if let Some(index) = delete_task {
                    let task_name = self.tasks.remove(index).name;
                    self.persist_tasks();
                    self.push_message(
                        MessageKind::System,
                        "Tasks",
                        format!("Deleted scheduled task '{}'.", task_name),
                    );
                }
            }
        });
    }

    fn render_browser_view(&mut self, ui: &mut Ui) {
        let browser_view = self.browser_view.clone();
        match browser_view {
            BrowserView::Start => self.render_start_page(ui),
            BrowserView::Loading { target } => self.render_loading_state(ui, &target),
            BrowserView::Ready(document) => self.render_document(ui, &document),
            BrowserView::Servo(view) => self.render_servo_view(ui, &view),
            BrowserView::Error { target, message } => {
                self.render_error_state(ui, &target, &message)
            }
        }
    }

    fn render_loading_state(&self, ui: &mut Ui, target: &str) {
        ui.vertical_centered(|ui| {
            ui.add_space(80.0);
            card_frame(ui, warm_shell(), |ui| {
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("Loading...").size(24.0).strong().color(ink()));
                    ui.label(RichText::new(target).color(link_blue()));
                    ui.add_space(12.0);
                    ui.spinner();
                    ui.add_space(12.0);
                    ui.label(
                        RichText::new(format!(
                            "Resolving via {} with shields active",
                            DNS_PROVIDER_NAME
                        ))
                        .color(muted()),
                    );
                });
            });
        });
    }

    fn render_error_state(&mut self, ui: &mut Ui, target: &str, message: &str) {
        ui.vertical_centered(|ui| {
            ui.add_space(80.0);
            card_frame(ui, warm_shell(), |ui| {
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("Page load failed").size(24.0).strong().color(ember()));
                    ui.label(RichText::new(target).color(link_blue()));
                    ui.add_space(8.0);
                    ui.label(RichText::new(message).color(Color32::from_rgb(255, 173, 59)));
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        if ui.add(primary_action("Retry")).clicked() {
                            self.navigate_to(target, false);
                        }
                        if ui.add(soft_action("Home", false)).clicked() {
                            self.open_home();
                        }
                    });
                });
            });
        });
    }

    fn render_start_page(&mut self, ui: &mut Ui) {
        let available = ui.available_size();

        ScrollArea::vertical().show(ui, |ui| {
            ui.add_space(available.y * 0.08);

            ui.vertical_centered(|ui| {
                ui.label(RichText::new("\u{1F6E1}").size(48.0).color(ember()));
                ui.add_space(6.0);
                ui.label(
                    RichText::new(if self.profile.name.trim().is_empty() {
                        "Arashi Browser".to_string()
                    } else {
                        format!("Welcome back, {}", self.profile.name.trim())
                    })
                    .size(28.0)
                    .strong()
                    .color(ink()),
                );
                ui.label(
                    RichText::new("Privacy-first browsing with local-first AI assistant")
                        .size(14.0)
                        .color(muted()),
                );
            });

            ui.add_space(20.0);

            ui.vertical_centered(|ui| {
                let max_width = (available.x * 0.6).min(600.0);
                ui.set_max_width(max_width);
                let search = ui.add_sized(
                    [max_width, 40.0],
                    TextEdit::singleline(&mut self.address_input)
                        .font(egui::TextStyle::Body)
                        .hint_text("\u{1F50D}  Search DuckDuckGo or enter a URL"),
                );
                if search.lost_focus()
                    && ui.input(|input| input.key_pressed(egui::Key::Enter))
                {
                    let target = self.address_input.clone();
                    self.navigate_to(&target, true);
                }
            });

            ui.add_space(30.0);

            ui.vertical_centered(|ui| {
                let card_width = (available.x * 0.6).min(600.0);
                ui.set_max_width(card_width);

                ui.columns(4, |cols| {
                    card_frame(&mut cols[0], warm_shell(), |ui| {
                        ui.vertical_centered(|ui| {
                            ui.label(
                                RichText::new(&format!("{}", self.blocked_navigation_count))
                                    .size(28.0)
                                    .strong()
                                    .color(ember()),
                            );
                            ui.label(RichText::new("Trackers\nBlocked").size(11.0).color(muted()));
                        });
                    });

                    card_frame(&mut cols[1], warm_shell(), |ui| {
                        ui.vertical_centered(|ui| {
                            ui.label(
                                RichText::new(&format!("{}", self.blocked_link_count))
                                    .size(28.0)
                                    .strong()
                                    .color(forest()),
                            );
                            ui.label(RichText::new("Links\nFiltered").size(11.0).color(muted()));
                        });
                    });

                    card_frame(&mut cols[2], warm_shell(), |ui| {
                        ui.vertical_centered(|ui| {
                            ui.label(
                                RichText::new(&format!(
                                    "{}",
                                    crate::shields::default_rule_count()
                                ))
                                .size(28.0)
                                .strong()
                                .color(shield_purple()),
                            );
                            ui.label(RichText::new("Shield\nRules").size(11.0).color(muted()));
                        });
                    });

                    card_frame(&mut cols[3], warm_shell(), |ui| {
                        ui.vertical_centered(|ui| {
                            ui.label(
                                RichText::new(&format!(
                                    "{}",
                                    self.history.len().saturating_sub(1)
                                ))
                                .size(28.0)
                                .strong()
                                .color(link_blue()),
                            );
                            ui.label(RichText::new("Pages\nVisited").size(11.0).color(muted()));
                        });
                    });
                });
            });

            ui.add_space(30.0);

            ui.vertical_centered(|ui| {
                let card_width = (available.x * 0.6).min(600.0);
                ui.set_max_width(card_width);

                card_frame(ui, warm_shell(), |ui| {
                    ui.label(RichText::new("Quick Access").size(14.0).strong().color(ink()));
                    ui.add_space(8.0);
                    ui.horizontal_wrapped(|ui| {
                        if ui.add(soft_action("\u{1F50D} DuckDuckGo", false)).clicked() {
                            self.navigate_to(SEARCH_HOME_URI, true);
                        }
                        if ui.add(soft_action("\u{1F310} Projecteo", false)).clicked() {
                            self.navigate_to("https://projecteo.dev", true);
                        }
                        if ui.add(soft_action("\u{1F464} Profile", false)).clicked() {
                            self.sidebar_open = true;
                            self.sidebar_tab = SidebarTab::Details;
                        }
                        if ui.add(soft_action("\u{1F4DD} Tasks", false)).clicked() {
                            self.sidebar_open = true;
                            self.sidebar_tab = SidebarTab::Tasks;
                        }
                        if ui.add(soft_action("\u{1F9E0} Memory", false)).clicked() {
                            self.sidebar_open = true;
                            self.sidebar_tab = SidebarTab::Memory;
                        }
                    });
                });
            });

            ui.add_space(20.0);

            ui.vertical_centered(|ui| {
                let card_width = (available.x * 0.6).min(600.0);
                ui.set_max_width(card_width);

                ui.horizontal_wrapped(|ui| {
                    badge(ui, SEARCH_ENGINE_NAME, pale_sky(), link_blue());
                    badge(ui, DNS_PROVIDER_NAME, mist_green(), forest());
                    badge(ui, self.runtime_label(), pale_sky(), link_blue());
                    badge(ui, "No Crypto", warm_sand(), ember());
                    badge(ui, "Local-first", mist_green(), forest());
                });
            });

            if self.history.len() > 1 {
                ui.add_space(20.0);
                ui.vertical_centered(|ui| {
                    let card_width = (available.x * 0.6).min(600.0);
                    ui.set_max_width(card_width);

                    card_frame(ui, warm_shell(), |ui| {
                        ui.label(RichText::new("Recent").size(14.0).strong().color(ink()));
                        ui.add_space(6.0);
                        let recents: Vec<(usize, String)> = self
                            .history
                            .iter()
                            .enumerate()
                            .rev()
                            .skip(1)
                            .take(6)
                            .map(|(i, u)| (i, u.clone()))
                            .collect();
                        for (index, url) in recents {
                            ui.horizontal(|ui| {
                                if ui
                                    .add(
                                        egui::Label::new(
                                            RichText::new(short_uri(&url)).color(link_blue()),
                                        )
                                        .sense(egui::Sense::click()),
                                    )
                                    .clicked()
                                {
                                    self.history_index = index;
                                    self.navigate_to(&url, false);
                                }
                            });
                        }
                    });
                });
            }
        });
    }

    fn render_servo_view(&mut self, ui: &mut Ui, view: &ServoView) {
        card_frame(ui, warm_shell(), |ui| {
            ui.label(RichText::new("Servo runtime active").size(24.0).strong().color(ink()));
            ui.label(RichText::new(&view.target).color(link_blue()));
            ui.add_space(10.0);
            ui.label(RichText::new(&view.message).color(muted()));
            if let Some(runtime_path) = &view.runtime_path {
                ui.add_space(6.0);
                ui.label(RichText::new("Runtime path").strong().color(muted()));
                ui.monospace(runtime_path);
            }
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                if ui.add(primary_action("Relaunch Servo")).clicked() {
                    let _ = self.servo_runtime.launch(&view.target);
                }
                if ui.add(soft_action("Reader copy", false)).clicked() {
                    let target = view.target.clone();
                    self.set_runtime(BrowserRuntime::Reader);
                    self.navigate_to(&target, false);
                }
                if ui.add(soft_action("External", false)).clicked() {
                    let _ = webbrowser::open(&view.target);
                }
            });
        });
    }

    fn render_document(&mut self, ui: &mut Ui, document: &DocumentView) {
        card_frame(ui, warm_shell(), |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new(&document.snapshot.title).size(22.0).strong().color(ink()));
                    ui.label(RichText::new(&document.snapshot.url).color(link_blue()));
                });

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.add(primary_action("External")).clicked() {
                        let _ = webbrowser::open(&document.snapshot.url);
                    }
                    if ui.add(soft_action("Save note", false)).clicked() {
                        match append_note(&logic::note_markdown(&document.snapshot)) {
                            Ok(path) => self.push_message(
                                MessageKind::System,
                                "Notes",
                                format!("Saved to {}", path.display()),
                            ),
                            Err(error) => self.push_message(
                                MessageKind::System,
                                "Save failed",
                                error.to_string(),
                            ),
                        }
                    }
                });
            });

            if !document.snapshot.headings.is_empty() {
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    for heading in document.snapshot.headings.iter().take(6) {
                        badge(ui, heading, pale_sky(), link_blue());
                    }
                    if document.blocked_links > 0 {
                        let label = format!("{} blocked", document.blocked_links);
                        badge(ui, &label, warm_sand(), ember());
                    }
                });
            }
        });

        ui.add_space(8.0);
        ui.columns(2, |columns| {
            card_frame(&mut columns[0], warm_shell(), |ui| {
                ui.label(RichText::new("Readable article").size(16.0).strong().color(ink()));
                ui.add_space(6.0);
                ScrollArea::vertical()
                    .id_salt("page_text")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.label(RichText::new(&document.snapshot.body).color(ink()));
                    });
            });

            card_frame(&mut columns[1], warm_shell(), |ui| {
                ui.label(RichText::new("Links").size(16.0).strong().color(ink()));
                if document.blocked_links > 0 {
                    ui.label(
                        RichText::new(format!(
                            "Shields removed {} tracker link(s).",
                            document.blocked_links
                        ))
                        .small()
                        .color(muted()),
                    );
                }
                ui.add_space(6.0);

                let links = document
                    .links
                    .links
                    .iter()
                    .take(20)
                    .cloned()
                    .collect::<Vec<_>>();

                ScrollArea::vertical()
                    .id_salt("page_links")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if links.is_empty() {
                            ui.label(
                                RichText::new("No links detected.")
                                    .color(muted()),
                            );
                        } else {
                            for link in links {
                                ui.horizontal(|ui| {
                                    let text = if link.text.trim().is_empty() {
                                        "Untitled"
                                    } else {
                                        link.text.trim()
                                    };
                                    if ui
                                        .add(
                                            egui::Label::new(
                                                RichText::new(text).color(link_blue()),
                                            )
                                            .sense(egui::Sense::click()),
                                        )
                                        .clicked()
                                    {
                                        self.navigate_to(&link.href, true);
                                    }
                                });
                                ui.add_space(2.0);
                            }
                        }
                    });
            });
        });
    }
}

fn apply_visuals(ctx: &EguiContext) {
    let mut visuals = egui::Visuals::dark();
    visuals.override_text_color = Some(ink());
    visuals.widgets.inactive.bg_fill = warm_shell();
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, muted());
    visuals.widgets.inactive.bg_stroke = Stroke::new(0.5, border());
    visuals.widgets.hovered.bg_fill = bg_hover();
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, ink());
    visuals.widgets.active.bg_fill = ember();
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    visuals.widgets.noninteractive.bg_fill = shell();
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, muted());
    visuals.selection.bg_fill = ember();
    visuals.selection.stroke = Stroke::new(1.0, Color32::WHITE);
    visuals.panel_fill = shell();
    visuals.window_fill = shell();
    visuals.extreme_bg_color = deep_navy();
    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.button_padding = egui::vec2(10.0, 6.0);
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    ctx.set_style(style);
}

fn render_message(ui: &mut Ui, message: &ChatMessage) {
    let (fill, text_color, title_color, align) = match message.kind {
        MessageKind::User => (
            ember(),
            Color32::WHITE,
            Color32::WHITE,
            Layout::right_to_left(Align::Min),
        ),
        MessageKind::Assistant => (
            warm_shell(),
            ink(),
            frost(),
            Layout::left_to_right(Align::Min),
        ),
        MessageKind::System => (
            Color32::from_rgb(45, 40, 30),
            Color32::from_rgb(255, 173, 59),
            Color32::from_rgb(255, 173, 59),
            Layout::left_to_right(Align::Min),
        ),
    };

    ui.with_layout(align, |ui| {
        egui::Frame::group(ui.style())
            .fill(fill)
            .corner_radius(egui::CornerRadius::same(8))
            .stroke(Stroke::new(0.5, border()))
            .inner_margin(egui::Margin::same(10))
            .show(ui, |ui| {
                ui.set_max_width(ui.available_width() * 0.88);
                ui.label(RichText::new(&message.title).strong().size(12.0).color(title_color));
                ui.add_space(2.0);
                ui.label(RichText::new(&message.body).color(text_color));
            });
    });
}

fn card_frame<R>(ui: &mut Ui, fill: Color32, add_contents: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::group(ui.style())
        .fill(fill)
        .corner_radius(egui::CornerRadius::same(8))
        .stroke(Stroke::new(0.5, border()))
        .inner_margin(egui::Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add_contents(ui)
        })
        .inner
}

fn primary_action(label: &str) -> egui::Button<'_> {
    egui::Button::new(RichText::new(label).strong().color(Color32::WHITE))
        .fill(ember())
        .corner_radius(egui::CornerRadius::same(6))
}

fn soft_action(label: &str, selected: bool) -> egui::Button<'_> {
    let fill = if selected { paper() } else { warm_shell() };
    let stroke_color = if selected { ember() } else { border() };
    let text = if selected { ember() } else { ink() };

    egui::Button::new(RichText::new(label).strong().color(text))
        .fill(fill)
        .corner_radius(egui::CornerRadius::same(6))
        .stroke(Stroke::new(0.5, stroke_color))
}

fn tab_action(label: &str, selected: bool, _dark_surface: bool) -> egui::Button<'_> {
    let (fill, text) = if selected {
        (ember(), Color32::WHITE)
    } else {
        (warm_shell(), muted())
    };

    egui::Button::new(RichText::new(label).strong().color(text))
        .fill(fill)
        .corner_radius(egui::CornerRadius::same(6))
        .stroke(Stroke::NONE)
}

fn badge(ui: &mut Ui, label: &str, fill: Color32, text_color: Color32) {
    egui::Frame::NONE
        .fill(fill)
        .corner_radius(egui::CornerRadius::same(4))
        .inner_margin(egui::Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.label(RichText::new(label).small().strong().color(text_color));
        });
}

fn status_row(ui: &mut Ui, title: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(title).strong().color(muted()));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(RichText::new(value).color(ink()));
        });
    });
}

fn nav_button(label: &str) -> egui::Button<'_> {
    egui::Button::new(RichText::new(label).size(16.0).color(ink()))
        .fill(Color32::TRANSPARENT)
        .corner_radius(egui::CornerRadius::same(4))
}

fn icon_toggle(label: &str, active: bool) -> egui::Button<'_> {
    let (fill, text) = if active {
        (ember(), Color32::WHITE)
    } else {
        (Color32::TRANSPARENT, muted())
    };
    egui::Button::new(RichText::new(label).size(16.0).color(text))
        .fill(fill)
        .corner_radius(egui::CornerRadius::same(4))
}

fn short_uri(uri: &str) -> String {
    let trimmed = uri
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .trim_start_matches("www.");

    if trimmed.len() > 42 {
        format!("{}...", &trimmed[..42])
    } else {
        trimmed.to_string()
    }
}

fn fetch_document(target: &str) -> Result<DocumentView> {
    let mut current_url = Url::parse(target)
        .with_context(|| format!("failed to parse navigation target {target}"))?;

    for _ in 0..MAX_REDIRECTS {
        let response = send_resolved_request(&current_url)?;

        if response.status().is_redirection() {
            let location = response
                .headers()
                .get(LOCATION)
                .context("redirect response did not include a location header")?
                .to_str()
                .context("redirect location was not valid UTF-8")?;

            current_url = current_url
                .join(location)
                .or_else(|_| Url::parse(location))
                .with_context(|| format!("failed to follow redirect from {current_url}"))?;
            continue;
        }

        let response = response
            .error_for_status()
            .with_context(|| format!("remote server returned an error for {current_url}"))?;
        let final_url = response.url().as_str().to_string();
        let html = response.text().context("failed to read response body")?;
        let mut document = parse_document(&final_url, &html)?;
        let review = crate::shields::filter_links(
            &document.snapshot.url,
            std::mem::take(&mut document.links.links),
        );
        document.blocked_links = review.blocked_links.len();
        document.blocked_link_samples = review
            .blocked_links
            .iter()
            .take(3)
            .map(|link| short_uri(&link.href))
            .collect::<Vec<_>>();
        document.links.links = review.visible_links;
        return Ok(document);
    }

    bail!("too many redirects while fetching {target}")
}

fn send_resolved_request(url: &Url) -> Result<Response> {
    let host = url
        .host_str()
        .with_context(|| format!("{} is missing a host", url))?;
    let port = url
        .port_or_known_default()
        .with_context(|| format!("{} does not expose a known port", url))?;

    let socket_addrs = resolve_host_through_opendns(host, port)?;
    let client = Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(20))
        .user_agent("ArashiBrowser/0.1 local-reader")
        .resolve_to_addrs(host, &socket_addrs)
        .build()
        .context("failed to build HTTP client")?;

    client
        .get(url.clone())
        .send()
        .with_context(|| format!("failed to fetch {url}"))
}

fn resolve_host_through_opendns(host: &str, port: u16) -> Result<Vec<SocketAddr>> {
    if let Ok(ip) = host.parse::<IpAddr>() {
        return Ok(vec![SocketAddr::new(ip, port)]);
    }

    if host.eq_ignore_ascii_case("localhost") {
        return Ok(vec![
            SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port),
            SocketAddr::new(IpAddr::V6(Ipv6Addr::LOCALHOST), port),
        ]);
    }

    let host = host.to_string();
    TokioRuntimeBuilder::new_current_thread()
        .enable_all()
        .build()
        .context("failed to start DNS runtime")?
        .block_on(async move {
            let mut builder =
                Resolver::builder_with_config(open_dns_config(), TokioRuntimeProvider::default());
            let options = builder.options_mut();
            options.use_hosts_file = ResolveHosts::Never;
            options.timeout = Duration::from_secs(4);
            options.attempts = 2;

            let resolver = builder
                .build()
                .context("failed to build OpenDNS resolver")?;
            let lookup = resolver
                .lookup_ip(host.as_str())
                .await
                .with_context(|| format!("OpenDNS could not resolve {}", host))?;

            let socket_addrs = lookup
                .iter()
                .map(|ip| SocketAddr::new(ip, port))
                .collect::<Vec<_>>();

            if socket_addrs.is_empty() {
                bail!("OpenDNS returned no addresses for {}", host)
            } else {
                Ok(socket_addrs)
            }
        })
}

fn open_dns_config() -> ResolverConfig {
    ResolverConfig::from_parts(
        None,
        Vec::new(),
        vec![
            NameServerConfig::udp_and_tcp(IpAddr::V4(Ipv4Addr::new(208, 67, 222, 222))),
            NameServerConfig::udp_and_tcp(IpAddr::V4(Ipv4Addr::new(208, 67, 220, 220))),
        ],
    )
}

fn parse_document(url: &str, html: &str) -> Result<DocumentView> {
    let document = Html::parse_document(html);
    let title_selector = Selector::parse("title").unwrap();
    let body_selector = Selector::parse("body").unwrap();
    let heading_selector = Selector::parse("h1, h2, h3").unwrap();
    let link_selector = Selector::parse("a[href]").unwrap();

    let title = document
        .select(&title_selector)
        .next()
        .map(|element| collapse_whitespace(&element.text().collect::<Vec<_>>().join(" ")))
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| url.to_string());

    let body_source = document
        .select(&body_selector)
        .next()
        .map(|body| body.text().collect::<Vec<_>>().join(" "))
        .unwrap_or_else(|| document.root_element().text().collect::<Vec<_>>().join(" "));

    let body = limit_text(&collapse_whitespace(&body_source), 16000);

    let headings = document
        .select(&heading_selector)
        .filter_map(|heading| {
            let value = collapse_whitespace(&heading.text().collect::<Vec<_>>().join(" "));
            (!value.is_empty()).then_some(value)
        })
        .take(12)
        .collect::<Vec<_>>();

    let base = Url::parse(url).ok();
    let links = document
        .select(&link_selector)
        .filter_map(|anchor| {
            let raw_href = anchor.value().attr("href")?;
            let resolved = base
                .as_ref()
                .and_then(|base_url| base_url.join(raw_href).ok())
                .map(|value| value.to_string())
                .unwrap_or_else(|| raw_href.to_string());
            let text = collapse_whitespace(&anchor.text().collect::<Vec<_>>().join(" "));
            Some(LinkItem {
                text,
                href: resolved,
            })
        })
        .take(50)
        .collect::<Vec<_>>();

    Ok(DocumentView {
        snapshot: PageSnapshot {
            title: title.clone(),
            url: url.to_string(),
            body,
            headings,
        },
        links: LinkCollection {
            title,
            url: url.to_string(),
            links,
        },
        blocked_links: 0,
        blocked_link_samples: Vec::new(),
    })
}

fn compact_preview(text: &str, limit: usize) -> String {
    let trimmed = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if trimmed.chars().count() <= limit {
        trimmed
    } else {
        format!("{}...", trimmed.chars().take(limit).collect::<String>())
    }
}

fn collapse_whitespace(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn limit_text(text: &str, limit: usize) -> String {
    let truncated = text.chars().take(limit).collect::<String>();
    if text.chars().count() > limit {
        format!("{}...", truncated)
    } else if truncated.is_empty() {
        "No readable page text was extracted.".into()
    } else {
        truncated
    }
}

// Brave-inspired dark theme palette
fn ink() -> Color32 {
    Color32::from_rgb(240, 240, 245)
}

fn muted() -> Color32 {
    Color32::from_rgb(134, 142, 164)
}

fn border() -> Color32 {
    Color32::from_rgb(72, 70, 96)
}

fn shell() -> Color32 {
    Color32::from_rgb(30, 30, 46)
}

fn warm_shell() -> Color32 {
    Color32::from_rgb(43, 42, 60)
}

fn paper() -> Color32 {
    Color32::from_rgb(55, 53, 75)
}

fn deep_navy() -> Color32 {
    Color32::from_rgb(22, 22, 38)
}

fn frost() -> Color32 {
    Color32::from_rgb(200, 210, 225)
}

fn ember() -> Color32 {
    Color32::from_rgb(251, 84, 43)
}

fn warm_sand() -> Color32 {
    Color32::from_rgb(60, 45, 35)
}

fn pale_sky() -> Color32 {
    Color32::from_rgb(35, 40, 65)
}

fn mist_green() -> Color32 {
    Color32::from_rgb(25, 50, 40)
}

fn forest() -> Color32 {
    Color32::from_rgb(42, 199, 105)
}

fn link_blue() -> Color32 {
    Color32::from_rgb(140, 160, 255)
}

fn bg_hover() -> Color32 {
    Color32::from_rgb(65, 63, 85)
}

fn shield_purple() -> Color32 {
    Color32::from_rgb(124, 92, 191)
}
