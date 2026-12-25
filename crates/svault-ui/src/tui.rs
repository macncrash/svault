//! First-class Ratatui 0.29 + Crossterm TUI (`svault tui`) running directly over `SvaultEngine`.
//!
//! 100% keyboard-driven with full parity across Factbook, Search, Ternary Triples (SPO/POS/OSP),
//! Playbooks, Pack Store Configurator, Nearest POIs + Braille Orthographic Globe, Chat, and live Themes.

use std::io;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use crossterm::execute;
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use ratatui::backend::CrosstermBackend;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::canvas::{Canvas, Line as CanvasLine, Points};
use ratatui::widgets::{Block, Borders, Clear, List, ListItem, Paragraph, Tabs, Wrap};
use ratatui::{Frame, Terminal};
use svault_core::geo::{embedded_world_coastlines, rank_nearest_pois};
use svault_engine::SvaultEngine;

use crate::keymap::command_registry;
use crate::theme::{discover_all_themes, ResolvedTheme};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tab {
    Factbook,
    Search,
    Triples,
    Playbooks,
    MapGlobe,
    Packs,
    Chat,
}

impl Tab {
    const ALL: [Tab; 7] = [
        Tab::Factbook,
        Tab::Search,
        Tab::Triples,
        Tab::Playbooks,
        Tab::MapGlobe,
        Tab::Packs,
        Tab::Chat,
    ];
    fn title(self) -> &'static str {
        match self {
            Tab::Factbook => "1:Factbook",
            Tab::Search => "2:Search",
            Tab::Triples => "3:Triples",
            Tab::Playbooks => "4:Playbooks",
            Tab::MapGlobe => "5:Globe/POI",
            Tab::Packs => "6:Pack Store",
            Tab::Chat => "7:Chat",
        }
    }
    fn idx(self) -> usize {
        Self::ALL.iter().position(|&t| t == self).unwrap_or(0)
    }
}

struct TuiApp {
    tab: Tab,
    themes: Vec<ResolvedTheme>,
    theme_idx: usize,
    input_mode: bool,
    input_buf: String,
    selected: usize,
    pending_chord: Option<char>,
    show_help: bool,
    globe_lon: f64,
    globe_lat: f64,
    globe_3d: bool,
    status_msg: String,
    chat_output: String,
    search_query: String,
    triple_filter: String,
}

pub async fn run_tui(engine: Arc<SvaultEngine>, initial_theme: &str) -> Result<()> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let themes = discover_all_themes();
    let theme_idx = themes
        .iter()
        .position(|t| t.slug == initial_theme)
        .unwrap_or(0);

    let mut app = TuiApp {
        tab: Tab::Factbook,
        themes,
        theme_idx,
        input_mode: false,
        input_buf: String::new(),
        selected: 0,
        pending_chord: None,
        show_help: false,
        globe_lon: -30.0,
        globe_lat: 20.0,
        globe_3d: true,
        status_msg: "Ready · Press '?' for keys, 'T' to switch themes, 'q' to quit".into(),
        chat_output: "Press 'i' to ask SVault (critical medical/water queries stay verbatim-only; general queries use configured local AI or offline search).".into(),
        search_query: "water".into(),
        triple_filter: String::new(),
    };

    let res = run_event_loop(&mut terminal, &engine, &mut app).await;

    let _ = disable_raw_mode();
    let _ = execute!(terminal.backend_mut(), LeaveAlternateScreen);
    let _ = terminal.show_cursor();
    res
}

async fn run_event_loop(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    engine: &Arc<SvaultEngine>,
    app: &mut TuiApp,
) -> Result<()> {
    loop {
        terminal.draw(|f| draw_ui(f, engine, app))?;

        if event::poll(Duration::from_millis(80))? {
            if let Event::Key(key) = event::read()? {
                if key.kind != KeyEventKind::Press {
                    continue;
                }
                if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
                    break;
                }

                if app.input_mode {
                    match key.code {
                        KeyCode::Esc => {
                            app.input_mode = false;
                            app.status_msg = "NORMAL mode".into();
                        }
                        KeyCode::Enter => {
                            let q = app.input_buf.trim().to_string();
                            app.input_mode = false;
                            match app.tab {
                                Tab::Search => {
                                    app.search_query = q;
                                    app.selected = 0;
                                    app.status_msg = format!("Searched: {}", app.search_query);
                                }
                                Tab::Triples => {
                                    app.triple_filter = q;
                                    app.selected = 0;
                                    app.status_msg = format!("Triple filter: {}", app.triple_filter);
                                }
                                Tab::Chat => {
                                    if !q.is_empty() {
                                        app.status_msg = "Querying SVault...".into();
                                        terminal.draw(|f| draw_ui(f, engine, app))?;
                                        match engine.ask(&q, &[]).await {
                                            Ok(ans) => {
                                                app.chat_output = format!(
                                                    "[mode: {}{}]\n\n{}",
                                                    ans.mode,
                                                    ans.model
                                                        .as_ref()
                                                        .map(|m| format!(" · {m}"))
                                                        .unwrap_or_default(),
                                                    ans.answer
                                                );
                                                app.status_msg = format!("Answered ({})", ans.mode);
                                            }
                                            Err(e) => {
                                                app.chat_output = format!("Error: {e}");
                                            }
                                        }
                                    }
                                }
                                _ => {
                                    app.tab = Tab::Search;
                                    app.search_query = q;
                                }
                            }
                        }
                        KeyCode::Backspace => {
                            app.input_buf.pop();
                        }
                        KeyCode::Char(c) => {
                            app.input_buf.push(c);
                        }
                        _ => {}
                    }
                    continue;
                }

                // Handle two-key chord (`g` / `e`)
                if let Some(prefix) = app.pending_chord.take() {
                    if let KeyCode::Char(c) = key.code {
                        match (prefix, c) {
                            ('g', 'f') => { app.tab = Tab::Factbook; app.selected = 0; }
                            ('g', 'm') => { app.tab = Tab::MapGlobe; app.selected = 0; }
                            ('g', 't') => { app.tab = Tab::Triples; app.selected = 0; }
                            ('g', 'p') => { app.tab = Tab::Playbooks; app.selected = 0; }
                            ('g', 'l') => { app.tab = Tab::Packs; app.selected = 0; }
                            ('g', 'c') => { app.tab = Tab::Chat; app.selected = 0; }
                            ('e', 'h') => {
                                app.tab = Tab::MapGlobe;
                                app.status_msg = "EMERGENCY: Nearest Hospitals ranked by distance & bearing".into();
                            }
                            ('e', 'w') => {
                                app.tab = Tab::Playbooks;
                                app.selected = 0;
                                app.status_msg = "EMERGENCY: Water Disinfection Reference Card".into();
                            }
                            ('e', 'e') => {
                                app.tab = Tab::Factbook;
                                app.status_msg = "EMERGENCY: Country Emergency Numbers (Factbook)".into();
                            }
                            _ => {}
                        }
                    }
                    continue;
                }

                match key.code {
                    KeyCode::Char('q') => break,
                    KeyCode::Esc => app.show_help = false,
                    KeyCode::Char('?') => app.show_help = !app.show_help,
                    KeyCode::Char('g') => app.pending_chord = Some('g'),
                    KeyCode::Char('e') => app.pending_chord = Some('e'),
                    KeyCode::Char('T') => {
                        app.theme_idx = (app.theme_idx + 1) % app.themes.len();
                        app.status_msg = format!("Theme: {}", app.themes[app.theme_idx].name);
                    }
                    KeyCode::Char('/') | KeyCode::Char('i') => {
                        app.input_mode = true;
                        app.input_buf.clear();
                        app.status_msg = "INSERT mode (Enter to run, Esc to cancel)".into();
                    }
                    KeyCode::Tab => {
                        let next = (app.tab.idx() + 1) % Tab::ALL.len();
                        app.tab = Tab::ALL[next];
                        app.selected = 0;
                    }
                    KeyCode::BackTab => {
                        let prev = (app.tab.idx() + Tab::ALL.len() - 1) % Tab::ALL.len();
                        app.tab = Tab::ALL[prev];
                        app.selected = 0;
                    }
                    KeyCode::Char('j') | KeyCode::Down => {
                        if app.tab == Tab::MapGlobe {
                            app.globe_lat = (app.globe_lat - 10.0).clamp(-75.0, 75.0);
                        } else {
                            app.selected = app.selected.saturating_add(1);
                        }
                    }
                    KeyCode::Char('k') | KeyCode::Up => {
                        if app.tab == Tab::MapGlobe {
                            app.globe_lat = (app.globe_lat + 10.0).clamp(-75.0, 75.0);
                        } else {
                            app.selected = app.selected.saturating_sub(1);
                        }
                    }
                    KeyCode::Char('h') | KeyCode::Left => {
                        if app.tab == Tab::MapGlobe {
                            app.globe_lon -= 15.0;
                        }
                    }
                    KeyCode::Char('l') | KeyCode::Right => {
                        if app.tab == Tab::MapGlobe {
                            app.globe_lon += 15.0;
                        }
                    }
                    KeyCode::Char('p') if app.tab == Tab::MapGlobe => {
                        app.globe_3d = !app.globe_3d;
                        app.status_msg = if app.globe_3d {
                            "3D Orthographic Braille Globe".into()
                        } else {
                            "2D Equirectangular Braille Map".into()
                        };
                    }
                    KeyCode::Char(' ') if app.tab == Tab::Packs => {
                        if let Ok(packs) = engine.store().list_packs() {
                            if let Some(p) = packs.get(app.selected) {
                                let _ = engine.toggle_pack(&p.id, !p.enabled);
                                app.status_msg = format!(
                                    "Pack '{}' -> {}",
                                    p.name,
                                    if !p.enabled { "ENABLED" } else { "DISABLED" }
                                );
                            }
                        }
                    }
                    KeyCode::Char(d @ '1'..='7') => {
                        let idx = (d as usize) - ('1' as usize);
                        app.tab = Tab::ALL[idx];
                        app.selected = 0;
                    }
                    _ => {}
                }
            }
        }
    }
    Ok(())
}

fn draw_ui(f: &mut Frame, engine: &Arc<SvaultEngine>, app: &TuiApp) {
    let theme = &app.themes[app.theme_idx];
    let bg = Style::default().bg(theme.canvas.to_tui()).fg(theme.ink_1.to_tui());
    f.render_widget(Block::default().style(bg), f.area());

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(10),
            Constraint::Length(3),
        ])
        .split(f.area());

    let snap = engine.status_snapshot().ok();
    let net_label = snap
        .as_ref()
        .map(|s| format!("{:?}", s.network.switch).to_uppercase())
        .unwrap_or_else(|| "AIRGAP".into());
    let llm_label = snap
        .as_ref()
        .map(|s| {
            if s.llm.mode == "none" {
                "NO-AI".into()
            } else {
                format!("{}:{}", s.llm.mode, s.llm.model)
            }
        })
        .unwrap_or_else(|| "NO-AI".into());

    let titles: Vec<Line> = Tab::ALL.iter().map(|t| Line::from(t.title())).collect();
    let tabs = Tabs::new(titles)
        .select(app.tab.idx())
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(theme.border_strong.to_tui()))
                .title(format!(
                    " SVault TUI · {net_label} · {llm_label} · {} ",
                    theme.name
                )),
        )
        .highlight_style(
            Style::default()
                .fg(theme.signal.to_tui())
                .add_modifier(Modifier::BOLD),
        );
    f.render_widget(tabs, chunks[0]);

    match app.tab {
        Tab::Factbook => draw_factbook(f, chunks[1], engine, app, theme),
        Tab::Search => draw_search(f, chunks[1], engine, app, theme),
        Tab::Triples => draw_triples(f, chunks[1], engine, app, theme),
        Tab::Playbooks => draw_playbooks(f, chunks[1], engine, app, theme),
        Tab::MapGlobe => draw_map_globe(f, chunks[1], engine, app, theme),
        Tab::Packs => draw_packs(f, chunks[1], engine, app, theme),
        Tab::Chat => draw_chat(f, chunks[1], app, theme),
    }

    let mode_tag = if app.input_mode {
        format!("INSERT> {}_", app.input_buf)
    } else if let Some(ch) = app.pending_chord {
        format!("CHORD({ch}…)")
    } else {
        format!("NORMAL · {}", app.status_msg)
    };
    let footer = Paragraph::new(Line::from(vec![
        Span::styled(
            " EMERGENCY: ee numbers · eh hospital · ew water ",
            Style::default()
                .bg(theme.signal.to_tui())
                .fg(theme.on_signal.to_tui())
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw("  "),
        Span::styled(mode_tag, Style::default().fg(theme.ink_2.to_tui())),
    ]))
    .block(Block::default().borders(Borders::ALL).border_style(Style::default().fg(theme.border.to_tui())));
    f.render_widget(footer, chunks[2]);

    if app.show_help {
        let area = centered_rect(70, 70, f.area());
        f.render_widget(Clear, area);
        let lines: Vec<Line> = command_registry()
            .into_iter()
            .map(|c| Line::from(format!("{:<10}  {:<22} {}", c.keys, c.title, c.description)))
            .collect();
        let help = Paragraph::new(lines)
            .block(
                Block::default()
                    .title(" SVault Keyboard Controls (Esc to close) ")
                    .borders(Borders::ALL)
                    .style(Style::default().bg(theme.surface.to_tui()).fg(theme.ink_1.to_tui())),
            )
            .wrap(Wrap { trim: false });
        f.render_widget(help, area);
    }
}

fn draw_factbook(f: &mut Frame, area: Rect, engine: &Arc<SvaultEngine>, app: &TuiApp, theme: &ResolvedTheme) {
    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(32), Constraint::Percentage(68)])
        .split(area);
    let countries = engine.store().list_factbook().unwrap_or_default();
    let idx = app.selected.min(countries.len().saturating_sub(1));
    let items: Vec<ListItem> = countries
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let prefix = if i == idx { "▌ " } else { "  " };
            let st = if i == idx {
                Style::default().fg(theme.signal.to_tui()).add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(theme.ink_1.to_tui())
            };
            ListItem::new(format!("{prefix}{} ({} / GEC {})", c.name, c.iso_a2, c.gec_code)).style(st)
        })
        .collect();
    f.render_widget(
        List::new(items).block(Block::default().title(" World Factbook (j/k) ").borders(Borders::ALL)),
        cols[0],
    );

    let detail = if let Some(c) = countries.get(idx) {
        format!(
            "{}  [ISO {} / {} · GEC {}]\nRegion: {} · Capital: {}\nCoordinates: {:.2}, {:.2}\nPopulation: {} · Area: {} km²\nLanguages: {}\n\nEmergency Numbers: {:?}\nPower Grid: {} @ {} · Plugs: {}\n\nClimate: {}\nTerrain: {}\nHazards: {}\nBorders: {}\nChokepoints: {}\n\nAs of: {} (Pack: {})",
            c.name, c.iso_a2, c.iso_a3, c.gec_code, c.region, c.capital, c.lat, c.lon,
            c.population, c.area_km2, c.languages.join(", "), c.emergency_numbers,
            c.voltage, c.frequency_hz, c.plug_types.join(", "), c.climate, c.terrain,
            c.hazards.join(", "), c.borders.join(", "), c.chokepoints.join(", "), c.as_of, c.pack_id
        )
    } else {
        "No Factbook countries enabled.".into()
    };
    f.render_widget(
        Paragraph::new(detail)
            .wrap(Wrap { trim: false })
            .block(Block::default().title(" Dossier ").borders(Borders::ALL)),
        cols[1],
    );
}

fn draw_search(f: &mut Frame, area: Rect, engine: &Arc<SvaultEngine>, app: &TuiApp, theme: &ResolvedTheme) {
    let res = engine.hybrid_search(&app.search_query, 10).ok();
    let mut lines = vec![Line::from(Span::styled(
        format!("Query: '{}' (press '/' to search)", app.search_query),
        Style::default().fg(theme.signal.to_tui()).add_modifier(Modifier::BOLD),
    ))];
    if let Some(r) = res {
        if let Some(n) = r.notice {
            lines.push(Line::from(Span::styled(n, Style::default().fg(theme.warn_fg.to_tui()))));
        }
        for c in r.citations {
            lines.push(Line::from(""));
            lines.push(Line::from(Span::styled(
                format!("[{}] {} ({})", c.index, c.title, c.pack_id),
                Style::default().fg(theme.ok_fg.to_tui()).add_modifier(Modifier::BOLD),
            )));
            lines.push(Line::from(c.snippet));
        }
    }
    f.render_widget(
        Paragraph::new(lines)
            .wrap(Wrap { trim: false })
            .block(Block::default().title(" Hybrid Search (FTS5 + Triples + Graph) ").borders(Borders::ALL)),
        area,
    );
}

fn draw_triples(f: &mut Frame, area: Rect, engine: &Arc<SvaultEngine>, app: &TuiApp, _theme: &ResolvedTheme) {
    let fstr = if app.triple_filter.is_empty() {
        None
    } else {
        Some(app.triple_filter.as_str())
    };
    let triples = engine.store().query_triples(fstr, None, None, 40).unwrap_or_default();
    let items: Vec<ListItem> = triples
        .iter()
        .map(|t| {
            ListItem::new(format!(
                "{:<16} │ {:<24} │ {:<34} [{}]",
                t.subject, t.predicate, t.object, t.pack_id
            ))
        })
        .collect();
    f.render_widget(
        List::new(items).block(
            Block::default()
                .title(format!(
                    " Ternary Triple Index (SPO/POS/OSP) · filter='{}' ('/' to filter) ",
                    app.triple_filter
                ))
                .borders(Borders::ALL),
        ),
        area,
    );
}

fn draw_playbooks(f: &mut Frame, area: Rect, engine: &Arc<SvaultEngine>, app: &TuiApp, theme: &ResolvedTheme) {
    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(34), Constraint::Percentage(66)])
        .split(area);
    let docs: Vec<_> = engine
        .store()
        .list_docs(None, 80)
        .unwrap_or_default()
        .into_iter()
        .filter(|d| d.kind == "card" || d.kind == "playbook")
        .collect();
    let idx = app.selected.min(docs.len().saturating_sub(1));
    let items: Vec<ListItem> = docs
        .iter()
        .enumerate()
        .map(|(i, d)| {
            let pfx = if i == idx { "▌ " } else { "  " };
            let st = if i == idx {
                Style::default().fg(theme.signal.to_tui()).add_modifier(Modifier::BOLD)
            } else {
                Style::default()
            };
            ListItem::new(format!("{pfx}{} [{}]", d.title, d.safety_class)).style(st)
        })
        .collect();
    f.render_widget(
        List::new(items).block(Block::default().title(" Playbooks & Action Cards ").borders(Borders::ALL)),
        cols[0],
    );
    let body = docs.get(idx).map(|d| d.body.clone()).unwrap_or_default();
    f.render_widget(
        Paragraph::new(body)
            .wrap(Wrap { trim: false })
            .block(Block::default().title(" Reference Content ").borders(Borders::ALL)),
        cols[1],
    );
}

fn draw_map_globe(f: &mut Frame, area: Rect, engine: &Arc<SvaultEngine>, app: &TuiApp, theme: &ResolvedTheme) {
    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(58), Constraint::Percentage(42)])
        .split(area);

    let coasts = embedded_world_coastlines();
    let pois = engine.store().list_pois(None).unwrap_or_default();
    let ranked = rank_nearest_pois(pois.clone(), app.globe_lat, app.globe_lon, 12);

    let canvas = Canvas::default()
        .block(
            Block::default()
                .title(format!(
                    " {} (hjkl rotate/pan · p toggle 2D/3D) ",
                    if app.globe_3d { "3D Orthographic Braille Globe" } else { "2D Braille World Map" }
                ))
                .borders(Borders::ALL),
        )
        .x_bounds([-180.0, 180.0])
        .y_bounds([-90.0, 90.0])
        .paint(|ctx| {
            for poly in &coasts {
                for win in poly.points.windows(2) {
                    if let (Some((x1, y1)), Some((x2, y2))) = (
                        project_point(win[0][1], win[0][0], app.globe_lat, app.globe_lon, app.globe_3d),
                        project_point(win[1][1], win[1][0], app.globe_lat, app.globe_lon, app.globe_3d),
                    ) {
                        if (x1 - x2).abs() < 120.0 {
                            ctx.draw(&CanvasLine {
                                x1,
                                y1,
                                x2,
                                y2,
                                color: theme.cat_1.to_tui(),
                            });
                        }
                    }
                }
            }
            let pts: Vec<(f64, f64)> = pois
                .iter()
                .filter_map(|p| project_point(p.lat, p.lon, app.globe_lat, app.globe_lon, app.globe_3d))
                .collect();
            ctx.draw(&Points {
                coords: &pts,
                color: theme.signal.to_tui(),
            });
        });
    f.render_widget(canvas, cols[0]);

    let items: Vec<ListItem> = ranked
        .iter()
        .map(|p| {
            ListItem::new(format!(
                "[{}] {} — {:.0} km @ {:.0}° ({})",
                p.kind.to_ascii_uppercase(),
                p.name,
                p.distance_km.unwrap_or(0.0),
                p.bearing_deg.unwrap_or(0.0),
                p.region
            ))
        })
        .collect();
    f.render_widget(
        List::new(items).block(
            Block::default()
                .title(format!(
                    " Nearest POIs from {:.1}, {:.1} ",
                    app.globe_lat, app.globe_lon
                ))
                .borders(Borders::ALL),
        ),
        cols[1],
    );
}

fn project_point(lat: f64, lon: f64, center_lat: f64, center_lon: f64, globe_3d: bool) -> Option<(f64, f64)> {
    if !globe_3d {
        return Some((lon, lat));
    }
    let phi = lat.to_radians();
    let lam = lon.to_radians();
    let phi0 = center_lat.to_radians();
    let lam0 = center_lon.to_radians();
    let cos_c = phi0.sin() * phi.sin() + phi0.cos() * phi.cos() * (lam - lam0).cos();
    if cos_c < 0.0 {
        return None; // back hemisphere
    }
    let x = phi.cos() * (lam - lam0).sin() * 140.0;
    let y = (phi0.cos() * phi.sin() - phi0.sin() * phi.cos() * (lam - lam0).cos()) * 82.0;
    Some((x, y))
}

fn draw_packs(f: &mut Frame, area: Rect, engine: &Arc<SvaultEngine>, app: &TuiApp, theme: &ResolvedTheme) {
    let packs = engine.store().list_packs().unwrap_or_default();
    let idx = app.selected.min(packs.len().saturating_sub(1));
    let items: Vec<ListItem> = packs
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let mark = if p.enabled { "[x]" } else { "[ ]" };
            let pfx = if i == idx { "▌ " } else { "  " };
            let st = if i == idx {
                Style::default().fg(theme.signal.to_tui()).add_modifier(Modifier::BOLD)
            } else {
                Style::default()
            };
            ListItem::new(format!(
                "{pfx}{mark} {} ({}) · {} docs · {} triples · {:?}",
                p.name, p.category, p.doc_count, p.triple_count, p.trust
            ))
            .style(st)
        })
        .collect();
    f.render_widget(
        List::new(items).block(
            Block::default()
                .title(" Vault Pack Store & Configurator (Space to enable/disable pack) ")
                .borders(Borders::ALL),
        ),
        area,
    );
}

fn draw_chat(f: &mut Frame, area: Rect, app: &TuiApp, _theme: &ResolvedTheme) {
    f.render_widget(
        Paragraph::new(app.chat_output.clone())
            .wrap(Wrap { trim: false })
            .block(
                Block::default()
                    .title(" SVault Grounded Copilot (press 'i' to ask) ")
                    .borders(Borders::ALL),
            ),
        area,
    );
}

fn centered_rect(percent_x: u16, percent_y: u16, r: Rect) -> Rect {
    let v = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage((100 - percent_y) / 2),
            Constraint::Percentage(percent_y),
            Constraint::Percentage((100 - percent_y) / 2),
        ])
        .split(r);
    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ])
        .split(v[1])[1]
}
