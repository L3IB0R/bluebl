//! Pintado de la interfaz: paneles tipo consola que colapsan a vista única
//! en pantallas estrechas (móvil / Termux).

use crate::app::{App, LineKind, Overlay, Panel};
use crate::commands;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph, Wrap};
use ratatui::Frame;

/// Dibuja el frame completo.
pub fn draw(f: &mut Frame, app: &mut App) {
    let pal = app.theme().palette.clone();
    let area = f.area();
    app.last_width = area.width;

    // Fondo del tema en toda la pantalla.
    f.render_widget(
        Block::default().style(Style::default().bg(pal.bg).fg(pal.fg)),
        area,
    );

    let wide = area.width >= 100;
    // En modo nodo no hay caja de escritura: el hueco lo ocupa el chat.
    let rows = if app.node_mode {
        Layout::vertical([
            Constraint::Length(1),
            Constraint::Min(4),
            Constraint::Length(0),
            Constraint::Length(1),
        ])
        .split(area)
    } else {
        Layout::vertical([
            Constraint::Length(1),
            Constraint::Min(4),
            Constraint::Length(app.density.input_height()),
            Constraint::Length(1),
        ])
        .split(area)
    };

    draw_header(f, app, rows[0]);
    if wide {
        draw_wide(f, app, rows[1]);
    } else {
        draw_narrow(f, app, rows[1]);
    }
    if !app.node_mode {
        draw_input(f, app, rows[2]);
    }
    draw_status(f, app, rows[3]);

    if app.overlay.is_some() {
        draw_overlay(f, app, area);
    }
}

fn style(color: Color) -> Style {
    Style::default().fg(color)
}

/// Texto de la confirmación de modo nodo. Honesto: dice lo que hace y lo
/// que no hace.
const NODO_TEXTO: &[&str] = &[
    "Modo nodo (repetidor)",
    "",
    "Tu equipo pasará a reenviar los paquetes que reciba",
    "hacia sus vecinos, con lo que la malla llega más lejos.",
    "",
    "Sólo se reenvía el chat público en difusión: no hay",
    "mensajes dirigidos ni privados entre teléfonos que",
    "puedas descifrar ni reenviar.",
    "",
    "Se activa con intro y se apaga con F6 (o /nodo).",
];

fn draw_header(f: &mut Frame, app: &App, area: Rect) {
    let pal = &app.theme().palette;
    let wide = area.width >= 100;
    let title = app.channel_title();
    let left = if wide {
        format!(" BlueBl · {title} ")
    } else {
        format!(" {title} ")
    };
    let right = format!(
        " {} · {} · {} ",
        app.density.display(),
        app.theme().name,
        app.panel.title()
    );
    let line = Line::from(vec![
        Span::styled(
            left,
            Style::default()
                .fg(pal.bg)
                .bg(pal.accent)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw(" "),
        Span::styled(
            "⌁ mesh ble · ",
            Style::default()
                .fg(pal.accent2)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(right, Style::default().fg(pal.dim)),
    ]);
    f.render_widget(
        Paragraph::new(line).style(Style::default().bg(pal.bg)),
        area,
    );
}

/// Pantalla ancha: pares a la izquierda, chat a la derecha.
fn draw_wide(f: &mut Frame, app: &App, area: Rect) {
    let cols = Layout::horizontal([Constraint::Length(26), Constraint::Min(40)]).split(area);
    draw_peers(f, app, cols[0]);
    draw_chat(f, app, cols[1], true);
}

/// Pantalla estrecha: un solo panel; Tab lo cambia.
fn draw_narrow(f: &mut Frame, app: &App, area: Rect) {
    match app.panel {
        Panel::Chat => draw_chat(f, app, area, false),
        Panel::Pares => draw_peers(f, app, area),
    }
}

fn panel_block<'a>(title: &'a str, app: &App, bordered: bool) -> Block<'a> {
    let pal = &app.theme().palette;
    let mut b = Block::default()
        .title(format!(" {title} "))
        .style(Style::default().fg(pal.fg).bg(pal.input_bg));
    if bordered {
        b = b.borders(Borders::ALL).border_style(style(pal.border));
    }
    b
}

fn draw_peers(f: &mut Frame, app: &App, area: Rect) {
    let pal = &app.theme().palette;
    let bordered = area.width >= 40;
    let lines: Vec<Line> = if app.peers.is_empty() {
        vec![Line::from(Span::styled(
            " (nadie cerca aún)",
            style(pal.dim),
        ))]
    } else {
        app.peers
            .iter()
            .enumerate()
            .map(|(i, p)| {
                // El cursor sólo se muestra con el foco en este panel.
                let (symbol, st) = if i == app.peer_sel && app.panel == Panel::Pares {
                    (
                        "▸ ",
                        Style::default()
                            .fg(pal.bg)
                            .bg(pal.accent)
                            .add_modifier(Modifier::BOLD),
                    )
                } else {
                    ("● ", Style::default().fg(pal.accent2))
                };
                let star = if p.verified { "★ " } else { "" };
                let lock = if p.direct && p.can_private { "🔒" } else { "" };
                Line::from(vec![
                    Span::styled(symbol, st),
                    Span::styled(star, Style::default().fg(pal.accent)),
                    Span::styled(p.nickname.clone(), style(pal.fg)),
                    Span::styled(format!(" {}", &p.id[..8]), style(pal.dim)),
                    Span::styled(lock, Style::default().fg(pal.accent)),
                ])
            })
            .collect()
    };
    f.render_widget(
        Paragraph::new(lines)
            .block(panel_block("Pares", app, bordered))
            .style(Style::default().fg(pal.fg).bg(pal.bg)),
        area,
    );
}

fn draw_chat(f: &mut Frame, app: &App, area: Rect, bordered: bool) {
    let pal = &app.theme().palette;
    let title = app.channel_title();
    let block = panel_block(&title, app, bordered);
    let inner = if bordered { block.inner(area) } else { area };
    f.render_widget(block.style(Style::default().fg(pal.fg).bg(pal.bg)), area);

    let pad = app.density.chat_padding();
    let inner = Rect {
        x: inner.x + 1,
        y: inner.y + pad,
        width: inner.width.saturating_sub(2),
        height: inner.height.saturating_sub(pad * 2),
    };
    if inner.height == 0 || inner.width == 0 {
        return;
    }

    let mut lines: Vec<Line> = Vec::with_capacity(app.lines().len());
    for msg in app.lines() {
        let ts = Span::styled(format!("[{}] ", msg.time), style(pal.dim));
        match msg.kind {
            LineKind::Own => lines.push(Line::from(vec![
                ts,
                Span::styled(
                    format!("{}: ", msg.sender),
                    Style::default()
                        .fg(pal.self_msg)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(msg.text.clone(), Style::default().fg(pal.fg)),
            ])),
            LineKind::Peer => {
                let mut spans = vec![
                    ts,
                    Span::styled(
                        format!("{}: ", msg.sender),
                        Style::default()
                            .fg(pal.accent2)
                            .add_modifier(Modifier::BOLD),
                    ),
                ];
                if msg.mentions_me {
                    spans.push(Span::styled(
                        " te mencionó ",
                        Style::default()
                            .fg(pal.bg)
                            .bg(pal.accent)
                            .add_modifier(Modifier::BOLD),
                    ));
                    spans.push(Span::styled(" ", Style::default().fg(pal.bg)));
                }
                let mut text_style = Style::default().fg(pal.peer_msg);
                if msg.mentions_me {
                    text_style = text_style.fg(pal.accent).add_modifier(Modifier::BOLD);
                }
                spans.push(Span::styled(msg.text.clone(), text_style));
                lines.push(Line::from(spans));
            }
            LineKind::System => lines.push(Line::from(vec![
                Span::styled(" ", Style::default().fg(pal.bg)),
                ts,
                Span::styled(msg.text.clone(), style(pal.system)),
            ])),
            LineKind::Error => lines.push(Line::from(vec![
                ts,
                Span::styled(msg.text.clone(), style(pal.error)),
            ])),
            LineKind::Action => lines.push(Line::from(vec![
                ts,
                Span::styled(
                    format!("* {} ", msg.sender),
                    Style::default()
                        .fg(pal.accent)
                        .add_modifier(Modifier::ITALIC),
                ),
                Span::styled(
                    msg.text.clone(),
                    Style::default()
                        .fg(pal.accent)
                        .add_modifier(Modifier::ITALIC),
                ),
            ])),
        }
    }

    // scroll desde el final (0 = anclado abajo).
    let visible = lines.len().saturating_sub(app.scroll);
    let start = visible.saturating_sub(inner.height as usize);
    let slice: Vec<Line> = lines
        .into_iter()
        .skip(start)
        .take(visible - start)
        .collect();

    f.render_widget(
        Paragraph::new(slice)
            .wrap(Wrap { trim: true })
            .style(Style::default().fg(pal.fg).bg(pal.bg)),
        inner,
    );
}

fn draw_input(f: &mut Frame, app: &App, area: Rect) {
    let pal = &app.theme().palette;
    let bordered = area.height >= 2;
    let input_title = if app.active_dm.is_some() {
        " privado cifrado · solo alcance directo "
    } else {
        " mensaje "
    };
    let mut block = Block::default()
        .title(input_title)
        .style(Style::default().fg(pal.fg).bg(pal.input_bg));
    if bordered {
        block = block
            .borders(Borders::ALL)
            .border_style(Style::default().fg(pal.accent).bg(pal.input_bg));
    }
    let inner = if bordered { block.inner(area) } else { area };
    f.render_widget(block, area);

    // Ventana de texto que contiene al cursor (entrada larga no rompe nada).
    let chars: Vec<char> = app.input.as_str().chars().collect();
    let cursor = app.input.cursor().min(chars.len());
    let width = inner.width as usize;
    let start = cursor.saturating_sub(width.saturating_sub(1));
    let end = (start + width).min(chars.len());
    let visible: String = chars[start..end].iter().collect();
    let col = (cursor - start) as u16;

    f.render_widget(
        Paragraph::new(Span::styled(
            visible,
            Style::default().fg(pal.fg).bg(pal.input_bg),
        )),
        inner,
    );
    // Cursor real del terminal sobre la posición del texto.
    f.set_cursor_position((inner.x + col, inner.y));
}

fn draw_status(f: &mut Frame, app: &App, area: Rect) {
    let pal = &app.theme().palette;
    let id = app.peer_id_hex();
    let left = format!(" ⌬ {} · {} pares ", &id[..8], app.peers.len());
    let channel = if app.active_dm.is_some() {
        String::from(" 🔒 privado")
    } else {
        format!(" {}", app.channel())
    };
    let status = format!(" {} ", app.status);

    // Pistas de atajos a la derecha, en tono discreto. Escalera: se pinta
    // la más completa que quepa entera en el ancho que sobra. En modo nodo
    // sólo hay una pista: cómo se sale.
    const PISTAS: [&str; 5] = [
        "F1 ayuda · ^W quién · ^P QR · ^T temas · ^Q salir",
        "F1 ayuda · ^W quién · ^P QR · ^Q salir",
        "F1 ayuda · ^W quién · ^Q salir",
        "F1 ayuda · ^Q salir",
        "F1 ayuda",
    ];
    const PISTA_NODO: [&str; 3] = [
        "F6 salir del nodo · F1 ayuda",
        "F6 salir · F1 ayuda",
        "F6 salir",
    ];

    let width = area.width as usize;
    let fijo = left.chars().count() + channel.chars().count() + status.chars().count();
    let escalera: &[&str] = if app.node_mode { &PISTA_NODO } else { &PISTAS };
    let pista = escalera
        .iter()
        .find(|p| fijo + p.chars().count() <= width)
        .copied();

    let mut spans = vec![
        Span::styled(
            left,
            Style::default()
                .fg(pal.status_bg)
                .bg(pal.accent)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(channel, Style::default().fg(pal.dim).bg(pal.status_bg)),
        Span::styled(status, Style::default().fg(pal.accent2).bg(pal.status_bg)),
    ];
    if let Some(pista) = pista {
        // Hueco hasta la derecha (si es cero, la pista queda pegada al
        // estado: también se lee bien).
        let hueco = width - fijo - pista.chars().count();
        spans.push(Span::raw(" ".repeat(hueco)));
        spans.push(Span::styled(
            pista,
            Style::default().fg(pal.dim).bg(pal.status_bg),
        ));
    }
    f.render_widget(
        Paragraph::new(Line::from(spans)).style(Style::default().bg(pal.status_bg)),
        area,
    );
}

fn draw_overlay(f: &mut Frame, app: &App, area: Rect) {
    let pal = &app.theme().palette;
    let w = match &app.overlay {
        // El QR pide su ancho exacto (si no cabe, se recorta).
        Some(Overlay::Pair { qr, .. }) if !qr.is_empty() => {
            let qr_w = qr.iter().map(|l| l.chars().count()).max().unwrap_or(0) as u16;
            (qr_w + 6).min(area.width).max(40)
        }
        _ => (area.width * 7 / 10).max(40).min(area.width),
    };
    let h = match &app.overlay {
        Some(Overlay::Help) => (commands::help_text().len() as u16 + 4).min(area.height),
        Some(Overlay::Themes { .. }) => (area.height * 8 / 10).max(10),
        Some(Overlay::Pair { qr, .. }) if qr.is_empty() => 8,
        Some(Overlay::Pair { qr, .. }) => (qr.len() as u16 + 4).min(area.height),
        Some(Overlay::Nodo) => (NODO_TEXTO.len() as u16 + 4).min(area.height),
        None => return,
    };
    let x = area.x + (area.width - w) / 2;
    let y = area.y + (area.height - h) / 2;
    let rect = Rect::new(x, y, w, h);

    f.render_widget(Clear, rect);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(style(pal.accent))
        .style(Style::default().fg(pal.fg).bg(pal.bg));

    match &app.overlay {
        Some(Overlay::Help) => {
            let lines: Vec<Line> = commands::help_text()
                .into_iter()
                .map(|l| Line::from(Span::styled(l, style(pal.fg))))
                .collect();
            let inner = block.inner(rect);
            f.render_widget(block.title(" ayuda "), rect);
            f.render_widget(Paragraph::new(lines), inner);
        }
        Some(Overlay::Pair { code, qr }) => {
            let inner = block.inner(rect);
            f.render_widget(block.title(" emparejamiento · esc cierra "), rect);
            let qr_w = qr.iter().map(|l| l.chars().count()).max().unwrap_or(0);
            let fits = !qr.is_empty()
                && (qr.len() as u16) + 2 <= inner.height
                && qr_w as u16 + 2 <= inner.width;
            if fits {
                // Blanco y negro puro: es lo que mejor lee una cámara.
                let lines: Vec<Line> = qr
                    .iter()
                    .map(|l| {
                        Line::from(Span::styled(
                            l.clone(),
                            Style::default().fg(Color::Black).bg(Color::White),
                        ))
                    })
                    .collect();
                f.render_widget(Paragraph::new(lines), inner);
            } else {
                // Terminal pequeña para el QR: la URL en texto, que al
                // teléfono también se la puede dictar o pegar.
                let mut lines = vec![Line::from(Span::styled(
                    " QR no cabe aquí — copia esta URL: ",
                    style(pal.error),
                ))];
                let width = (inner.width as usize).max(10);
                let mut rest = code.as_str();
                while !rest.is_empty() {
                    let take = rest.len().min(width);
                    let (head, tail) = rest.split_at(take);
                    lines.push(Line::from(Span::styled(head, style(pal.fg))));
                    rest = tail;
                }
                f.render_widget(Paragraph::new(lines), inner);
            }
        }
        Some(Overlay::Nodo) => {
            let inner = block.inner(rect);
            f.render_widget(block.title(" modo nodo · intro activa · esc cierra "), rect);
            let lines: Vec<Line> = NODO_TEXTO
                .iter()
                .map(|l| Line::from(Span::styled(*l, style(pal.fg))))
                .collect();
            f.render_widget(Paragraph::new(lines), inner);
        }
        Some(Overlay::Themes { selected }) => {
            let inner = block.inner(rect);
            f.render_widget(block.title(" temas · intro aplica · esc cierra "), rect);
            let mut lines: Vec<Line> = Vec::new();
            let mut idx = 0usize;
            for cat in crate::themes::Category::ALL {
                lines.push(Line::from(Span::styled(
                    format!("── {} ", cat.name()),
                    Style::default()
                        .fg(pal.accent2)
                        .add_modifier(Modifier::BOLD),
                )));
                for theme in app.themes.iter().filter(|t| t.category == cat) {
                    let is_sel = idx == *selected;
                    let (sym, st) = if is_sel {
                        (
                            "▸ ",
                            Style::default()
                                .fg(pal.bg)
                                .bg(pal.accent)
                                .add_modifier(Modifier::BOLD),
                        )
                    } else {
                        ("  ", Style::default().fg(pal.fg))
                    };
                    lines.push(Line::from(vec![
                        Span::styled(sym, st),
                        Span::styled(format!("{:20}", theme.name), st),
                        Span::styled(theme.id, Style::default().fg(pal.dim)),
                    ]));
                    idx += 1;
                }
            }
            // Ajusta el desplazamiento para que la selección sea visible.
            let sel_line = lines
                .iter()
                .take_while(|l| {
                    !l.spans.iter().any(|s| s.content.starts_with('▸'))
                        || !l
                            .spans
                            .iter()
                            .any(|s| s.content.contains(app.themes[*selected].name))
                })
                .count();
            let offset = (sel_line as u16).saturating_sub(inner.height.saturating_sub(3));
            f.render_widget(
                Paragraph::new(lines)
                    .scroll((offset, 0))
                    .style(Style::default().fg(pal.fg)),
                inner,
            );
        }
        None => {}
    }
}
