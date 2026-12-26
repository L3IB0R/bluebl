//! Estado de la aplicación: chat, pares, mensajes, entrada y overlays.

use crate::commands::{self, Command};
use crate::config::Config;
use crate::identity::Identity;
use crate::mesh::MeshEvent;
use crate::themes::{self, Theme};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::Receiver;

/// Densidad de la interfaz (equivalente al ajuste de tamaño de letra del
/// terminal: controla el aire entre líneas y la altura de la entrada).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Density {
    Compacto,
    Comodo,
    Grande,
}

impl Density {
    pub fn parse(s: &str) -> Option<Density> {
        match s.trim().to_ascii_lowercase().as_str() {
            "compacto" | "compact" => Some(Density::Compacto),
            "comodo" | "cómodo" | "comfortable" => Some(Density::Comodo),
            "grande" | "large" => Some(Density::Grande),
            _ => None,
        }
    }

    pub fn name(&self) -> &'static str {
        match self {
            Density::Compacto => "compacto",
            Density::Comodo => "comodo",
            Density::Grande => "grande",
        }
    }

    /// Nombre para mostrar (con acento).
    pub fn display(&self) -> &'static str {
        match self {
            Density::Compacto => "compacto",
            Density::Comodo => "cómodo",
            Density::Grande => "grande",
        }
    }

    /// Altura del cuadro de entrada en líneas.
    pub fn input_height(&self) -> u16 {
        match self {
            Density::Compacto => 1,
            Density::Comodo => 3,
            Density::Grande => 4,
        }
    }

    /// Margen vertical alrededor del chat.
    pub fn chat_padding(&self) -> u16 {
        match self {
            Density::Compacto => 0,
            Density::Comodo => 0,
            Density::Grande => 1,
        }
    }
}

/// Panel activo (para pantallas estrechas: un solo panel visible, Tab
/// lo cambia). Sólo hay un canal (#general), así que los paneles son el
/// chat y la lista de pares.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Panel {
    Chat,
    Pares,
}

impl Panel {
    pub fn next(&self) -> Panel {
        match self {
            Panel::Chat => Panel::Pares,
            Panel::Pares => Panel::Chat,
        }
    }

    pub fn title(&self) -> &'static str {
        match self {
            Panel::Chat => "Chat",
            Panel::Pares => "Pares",
        }
    }
}

/// Capa superpuesta (ayuda o selector de temas).
#[derive(Clone, Debug)]
pub enum Overlay {
    Help,
    Themes {
        selected: usize,
    },
    /// Código de emparejamiento con su QR.
    Pair {
        code: String,
        qr: Vec<String>,
    },
    /// Confirmación para entrar en modo nodo (repetidor).
    Nodo,
}

/// Contacto verificado por emparejamiento: no es un random de la malla.
#[derive(Clone, Debug)]
pub struct Contact {
    pub id: String,
    pub nickname: String,
    pub noise_public: String,
    pub signing_public: String,
}

/// Clase de una línea del chat.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum LineKind {
    Own,
    Peer,
    System,
    Error,
    Action,
}

/// Una línea del chat.
#[derive(Clone, Debug)]
pub struct ChatLine {
    pub time: String,
    pub kind: LineKind,
    pub sender: String,
    pub text: String,
    /// El mensaje menciona con @apodo a este equipo.
    pub mentions_me: bool,
}

/// Un par visto en la malla.
#[derive(Clone, Debug)]
pub struct Peer {
    pub id: String,
    pub nickname: String,
    /// Contacto verificado por emparejamiento (★): no es un random.
    pub verified: bool,
    /// Claves públicas del announce (hex): con ellas se calcula la huella
    /// para compararla con la del teléfono y se guarda el contacto.
    pub noise_public: String,
    pub signing_public: String,
    /// El anuncio declara la capacidad de privados cifrados.
    pub can_private: bool,
    /// Hay enlace BLE directo ahora mismo (requisito del privado).
    pub direct: bool,
}

/// Caja de texto con cursor por caracteres (UTF-8 seguro).
#[derive(Clone, Debug, Default)]
pub struct Input {
    text: Vec<char>,
    cursor: usize,
}

impl Input {
    pub fn as_str(&self) -> String {
        self.text.iter().collect()
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    pub fn cursor(&self) -> usize {
        self.cursor
    }

    pub fn insert(&mut self, c: char) {
        self.text.insert(self.cursor, c);
        self.cursor += 1;
    }

    pub fn backspace(&mut self) {
        if self.cursor > 0 {
            self.cursor -= 1;
            self.text.remove(self.cursor);
        }
    }

    pub fn delete(&mut self) {
        if self.cursor < self.text.len() {
            self.text.remove(self.cursor);
        }
    }

    pub fn left(&mut self) {
        self.cursor = self.cursor.saturating_sub(1);
    }

    pub fn right(&mut self) {
        if self.cursor < self.text.len() {
            self.cursor += 1;
        }
    }

    pub fn home(&mut self) {
        self.cursor = 0;
    }

    pub fn end(&mut self) {
        self.cursor = self.text.len();
    }

    pub fn clear(&mut self) {
        self.text.clear();
        self.cursor = 0;
    }
}

/// Único canal de la malla: todo el chat pasa por aquí (el resto de
/// canales y los MDs se retiraron por incompatibilidad con la app).
pub const GENERAL: &str = "#general";

/// Estado completo de BlueBl.
pub struct App {
    pub running: bool,
    pub identity: Identity,
    pub nickname: String,
    pub config: Config,
    pub themes: Vec<Theme>,
    pub theme_idx: usize,
    pub density: Density,
    pub messages: HashMap<String, Vec<ChatLine>>,
    /// Hilo privado abierto: peer ID del destinatario (None = #general).
    pub active_dm: Option<String>,
    /// Peers con enlace BLE directo (según el backend).
    pub direct_peers: HashSet<String>,
    pub peers: Vec<Peer>,
    /// Selección dentro del panel Pares (↑↓ con el foco ahí).
    pub peer_sel: usize,
    /// Contactos verificados (emparejados): peer id → contacto.
    pub contacts: HashMap<String, Contact>,
    pub input: Input,
    pub status: String,
    pub panel: Panel,
    pub overlay: Option<Overlay>,
    /// Líneas contadas desde abajo; 0 = anclado al final.
    pub scroll: usize,
    pub rx: Receiver<MeshEvent>,
    /// Emisor hacia la radio (None = sin backend: sólo mensajes locales).
    pub net: Option<crate::net::NetTx>,
    /// Último ancho alto para decidir el layout (lo escribe ui).
    pub last_width: u16,
    /// Modo nodo (repetidor): reenvía paquetes entre vecinos y la
    /// interfaz se queda en vista mínima, sin caja de escritura.
    pub node_mode: bool,
}

impl App {
    pub fn new(config: Config, rx: Receiver<MeshEvent>, identity: Identity) -> App {
        let themes = themes::all_themes();
        let theme_idx = themes
            .iter()
            .position(|t| t.id == config.theme)
            .unwrap_or(0);
        let density = Density::parse(&config.density).unwrap_or(Density::Comodo);
        let contacts = load_contacts(&config);
        let mut messages = HashMap::new();
        messages.insert(
            GENERAL.to_string(),
            vec![ChatLine {
                time: now_hm(),
                kind: LineKind::System,
                sender: String::new(),
                text: "bienvenida a BlueBl · escribe /help para los comandos".into(),
                mentions_me: false,
            }],
        );
        App {
            running: true,
            identity,
            nickname: config.nick.clone(),
            config,
            themes,
            theme_idx,
            density,
            messages,
            active_dm: None,
            direct_peers: HashSet::new(),
            peers: Vec::new(),
            peer_sel: 0,
            contacts,
            input: Input::default(),
            status: "sin radio (fase de protocolo)".into(),
            panel: Panel::Chat,
            overlay: None,
            scroll: 0,
            rx,
            net: None,
            last_width: 0,
            node_mode: false,
        }
    }

    /// Conecta la radio: todo lo que se envíe saldrá por la malla.
    pub fn attach_net(&mut self, tx: crate::net::NetTx) {
        self.net = Some(tx);
        self.status = "conectando la radio…".into();
    }

    pub fn theme(&self) -> &Theme {
        &self.themes[self.theme_idx]
    }

    /// Canal público único: #general (se conserva para la cabecera).
    pub fn channel(&self) -> &'static str {
        GENERAL
    }

    /// Clave del hilo visible: `#general` o `dm:<peer_id>`.
    pub fn channel_key(&self) -> String {
        match &self.active_dm {
            Some(id) => format!("dm:{id}"),
            None => GENERAL.to_string(),
        }
    }

    /// Título visible del hilo activo.
    pub fn channel_title(&self) -> String {
        match &self.active_dm {
            None => GENERAL.to_string(),
            Some(id) => {
                let p = self.peers.iter().find(|p| &p.id == id);
                let name = p
                    .map(|p| p.nickname.clone())
                    .unwrap_or_else(|| id.chars().take(8).collect());
                let link = p.is_some_and(|p| p.direct);
                format!(
                    "Privado con {name} · {}",
                    if link {
                        "solo alcance directo (enlace activo)"
                    } else {
                        "sin enlace directo"
                    }
                )
            }
        }
    }

    pub fn lines(&self) -> &[ChatLine] {
        let key = self.channel_key();
        self.messages
            .get(&key)
            .map(|v| v.as_slice())
            .unwrap_or(&[])
    }

    /// peer id local en hex (16 chars).
    pub fn peer_id_hex(&self) -> String {
        hex::encode(self.identity.peer_id())
    }

    fn push_line(&mut self, line: ChatLine) {
        let ch = self.channel_key();
        self.push_line_in(&ch, line);
    }

    fn push_line_in(&mut self, ch: &str, line: ChatLine) {
        let list = self.messages.entry(ch.to_string()).or_default();
        list.push(line);
        // Límite de memoria.
        if list.len() > 2_000 {
            let drain = list.len() - 2_000;
            list.drain(0..drain);
        }
        if ch == self.channel_key() {
            self.scroll = 0;
        }
    }

    /// Vuelve al chat público #general.
    pub fn open_general(&mut self) {
        self.active_dm = None;
        self.panel = Panel::Chat;
        self.scroll = 0;
    }

    /// Abre el hilo privado con un peer (por peer ID).
    pub fn open_dm(&mut self, peer_id: &str) {
        let Some(p) = self.peers.iter().find(|p| p.id == peer_id).cloned() else {
            self.error(format!(
                "no veo a «{}» en la malla — prueba /who",
                &peer_id.chars().take(8).collect::<String>()
            ));
            return;
        };
        if !p.can_private {
            self.error(format!(
                "{} usa una versión sin privados cifrados; pídele actualizar BlueBl",
                p.nickname
            ));
            return;
        }
        self.active_dm = Some(p.id.clone());
        self.panel = Panel::Chat;
        self.scroll = 0;
        let key = format!("dm:{}", p.id);
        self.messages.entry(key).or_default();
        if !p.direct {
            self.error(format!(
                "privado con {} · sin enlace directo: acércate para poder enviar",
                p.nickname
            ));
        }
    }

    pub fn system(&mut self, text: impl Into<String>) {
        self.push_line(ChatLine {
            time: now_hm(),
            kind: LineKind::System,
            sender: String::new(),
            text: text.into(),
            mentions_me: false,
        });
    }

    pub fn error(&mut self, text: impl Into<String>) {
        self.push_line(ChatLine {
            time: now_hm(),
            kind: LineKind::Error,
            sender: String::new(),
            text: text.into(),
            mentions_me: false,
        });
    }

    /// Desplaza hacia arriba (hacia líneas más antiguas).
    pub fn scroll_up(&mut self, n: usize) {
        let max = self.lines().len().saturating_sub(1);
        self.scroll = (self.scroll + n).min(max);
    }

    /// Desplaza hacia abajo; al llegar al final se ancla.
    pub fn scroll_down(&mut self, n: usize) {
        self.scroll = self.scroll.saturating_sub(n);
    }

    pub fn scroll_bottom(&mut self) {
        self.scroll = 0;
    }

    /// Mueve la selección de par (foco en el panel Pares).
    fn move_peer(&mut self, delta: isize) {
        if self.peers.is_empty() {
            return;
        }
        let last = self.peers.len() - 1;
        let cur = self.peer_sel.min(last) as isize;
        self.peer_sel = (cur + delta).clamp(0, last as isize) as usize;
    }

    /// Muestra una huella digital para comparar con la del teléfono
    /// (la app la muestra bajo el icono de candado del contacto).
    /// Sin apodo: la nuestra; con apodo: la de ese par de la malla.
    fn print_fingerprint(&mut self, nick: Option<&str>) {
        match nick {
            None => {
                let fp = crate::pairing::fingerprint(&self.identity.noise_public());
                self.system("tu huella (compárala con la del teléfono):");
                for line in crate::pairing::format_fingerprint(&fp).lines() {
                    self.system(format!("  {line}"));
                }
            }
            Some(name) => {
                let Some(p) = self
                    .peers
                    .iter()
                    .find(|p| p.nickname.eq_ignore_ascii_case(name))
                    .cloned()
                else {
                    self.error(format!("no veo a «{name}» en la malla — prueba /who"));
                    return;
                };
                let Some(fp) = crate::pairing::fingerprint_from_hex(&p.noise_public) else {
                    self.error("la clave pública de ese par es ilegible");
                    return;
                };
                self.system(format!("huella de {} ({}):", p.nickname, &p.id[..8]));
                for line in crate::pairing::format_fingerprint(&fp).lines() {
                    self.system(format!("  {line}"));
                }
                self.system(format!(
                    "si coincide con la del teléfono: /accept {}",
                    p.nickname
                ));
            }
        }
    }

    /// Procesa los eventos que llegan del backend de malla.
    pub fn drain_mesh(&mut self) {
        while let Ok(ev) = self.rx.try_recv() {
            match ev {
                MeshEvent::PeerJoined {
                    id,
                    nickname,
                    noise_public,
                    signing_public,
                    can_private,
                } => {
                    // Un contacto se verifica por sus claves: si cambian,
                    // no es (ya no es) la persona que emparejaste.
                    let known = self.contacts.get(&id);
                    let verified = known.is_some_and(|c| {
                        c.noise_public == noise_public && c.signing_public == signing_public
                    });
                    match self.peers.iter().position(|p| p.id == id) {
                        None => {
                            self.peers.push(Peer {
                                id: id.clone(),
                                nickname: nickname.clone(),
                                verified,
                                noise_public: noise_public.clone(),
                                signing_public: signing_public.clone(),
                                can_private,
                                direct: self.direct_peers.contains(&id),
                            });
                            if verified {
                                self.system(format!("★ {nickname} — contacto verificado"));
                            } else if known.is_some() {
                                self.system(format!(
                                    "⚠ {nickname} está en tus contactos pero su clave cambió"
                                ));
                            } else {
                                self.system(format!("• {nickname} se une a la malla"));
                            }
                        }
                        Some(pos) => {
                            // Anuncio repetido: se actualiza el apodo, las
                            // claves y el estado de contacto sin spamear el
                            // chat.
                            let p = &mut self.peers[pos];
                            if p.nickname != nickname {
                                p.nickname = nickname;
                            }
                            p.verified = verified;
                            p.noise_public = noise_public;
                            p.signing_public = signing_public;
                            p.can_private = can_private;
                        }
                    }
                }
                MeshEvent::DirectLink { id, direct } => {
                    if direct {
                        self.direct_peers.insert(id.clone());
                    } else {
                        self.direct_peers.remove(&id);
                    }
                    if let Some(p) = self.peers.iter_mut().find(|p| p.id == id) {
                        p.direct = direct;
                    }
                }
                MeshEvent::PrivateMessage { from, nick, text } => {
                    let sender = self
                        .peers
                        .iter()
                        .find(|p| p.id == from)
                        .map(|p| p.nickname.clone())
                        .or(nick.filter(|n| !n.is_empty()))
                        .unwrap_or_else(|| from.chars().take(8).collect());
                    let key = format!("dm:{from}");
                    self.push_line_in(
                        &key,
                        ChatLine {
                            time: now_hm(),
                            kind: LineKind::Peer,
                            sender: sender.clone(),
                            text,
                            mentions_me: false,
                        },
                    );
                    if self.active_dm.as_deref() != Some(from.as_str()) {
                        let notice = format!(
                            "🔒 privado nuevo de {sender} — ábrelo con /dm {sender} o en Pares"
                        );
                        self.push_line_in(
                            GENERAL,
                            ChatLine {
                                time: now_hm(),
                                kind: LineKind::System,
                                sender: String::new(),
                                text: notice,
                                mentions_me: false,
                            },
                        );
                    }
                }
                MeshEvent::PrivateFailed { id } => {
                    let name = self
                        .peers
                        .iter()
                        .find(|p| p.id == id)
                        .map(|p| p.nickname.clone())
                        .unwrap_or_else(|| id.chars().take(8).collect::<String>());
                    let key = format!("dm:{id}");
                    self.push_line_in(
                        &key,
                        ChatLine {
                            time: now_hm(),
                            kind: LineKind::Error,
                            sender: String::new(),
                            text: format!(
                                "no se pudo entregar a {name}: sin enlace directo (solo viaja a quien está cerca)"
                            ),
                            mentions_me: false,
                        },
                    );
                }
                MeshEvent::PeerLeft { id } => {
                    self.direct_peers.remove(&id);
                    if let Some(pos) = self.peers.iter().position(|p| p.id == id) {
                        let p = self.peers.remove(pos);
                        self.system(format!("• {} deja la malla", p.nickname));
                    }
                }
                MeshEvent::Message {
                    from,
                    nick,
                    channel,
                    text,
                    mentions,
                } => {
                    // Nuestro propio eco (malla con saltos): ya está en el chat.
                    if from == self.peer_id_hex() {
                        continue;
                    }
                    // Sólo existe #general: un mensaje de otro canal o un MD
                    // no se muestra — jamás se cuela en el general.
                    if channel.as_deref().is_some_and(|c| c != GENERAL) {
                        continue;
                    }
                    // Apodo: announce validado > declaración del payload > id.
                    let sender = self
                        .peers
                        .iter()
                        .find(|p| p.id == from)
                        .map(|p| p.nickname.clone())
                        .or(nick.filter(|n| !n.is_empty()))
                        .unwrap_or_else(|| from.chars().take(8).collect());

                    let mentions_me = mentions_me(&mentions, &self.nickname);
                    self.push_line_in(
                        GENERAL,
                        ChatLine {
                            time: now_hm(),
                            kind: LineKind::Peer,
                            sender,
                            text,
                            mentions_me,
                        },
                    );
                }
                MeshEvent::Status(s) => self.status = s,
            }
        }
    }

    /// Procesa una tecla pulsada.
    pub fn on_key(&mut self, key: KeyEvent) {
        // Salida y atajos: los comandos que más se usan, a un toque de
        // distancia. Todos van por el mismo camino que la barra `/…`.
        if key.modifiers.contains(KeyModifiers::CONTROL) {
            match key.code {
                KeyCode::Char('q') | KeyCode::Char('c') => {
                    self.running = false;
                    return;
                }
                KeyCode::Char('h') | KeyCode::Char('?') => {
                    return self.run_command(Command::Help);
                }
                KeyCode::Char('w') => return self.run_command(Command::Who),
                KeyCode::Char('f') => return self.run_command(Command::Fp(None)),
                KeyCode::Char('l') => return self.run_command(Command::Clear),
                KeyCode::Char('p') => return self.run_command(Command::Pair),
                KeyCode::Char('n') => {
                    return self.run_command(Command::Nick(String::new()));
                }
                KeyCode::Char('t') => {
                    self.overlay = Some(Overlay::Themes {
                        selected: self.theme_idx,
                    });
                    return;
                }
                _ => {}
            }
        }

        // Overlays: se cierran o se navegan antes que nada.
        if let Some(overlay) = self.overlay.take() {
            match overlay {
                Overlay::Help => match key.code {
                    KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q') | KeyCode::F(1) => {}
                    _ => self.overlay = Some(Overlay::Help),
                },
                Overlay::Pair { code, qr } => match key.code {
                    KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q') => {}
                    _ => self.overlay = Some(Overlay::Pair { code, qr }),
                },
                Overlay::Nodo => match key.code {
                    KeyCode::Esc | KeyCode::Char('n') | KeyCode::Char('q') => {}
                    KeyCode::Enter | KeyCode::Char('s') => self.enter_node(),
                    _ => self.overlay = Some(Overlay::Nodo),
                },
                Overlay::Themes { mut selected } => match key.code {
                    KeyCode::Esc | KeyCode::Char('q') => {}
                    KeyCode::Up => {
                        selected = selected.saturating_sub(1);
                        self.overlay = Some(Overlay::Themes { selected });
                    }
                    KeyCode::Down => {
                        selected = (selected + 1).min(self.themes.len() - 1);
                        self.overlay = Some(Overlay::Themes { selected });
                    }
                    KeyCode::PageUp => {
                        selected = selected.saturating_sub(10);
                        self.overlay = Some(Overlay::Themes { selected });
                    }
                    KeyCode::PageDown => {
                        selected = (selected + 10).min(self.themes.len() - 1);
                        self.overlay = Some(Overlay::Themes { selected });
                    }
                    KeyCode::Enter | KeyCode::Char(' ') => {
                        self.theme_idx = selected;
                        self.config.theme = self.themes[selected].id.to_string();
                        self.config.save();
                        self.system(format!(
                            "tema: {} ({})",
                            self.themes[selected].name,
                            self.themes[selected].category.name()
                        ));
                    }
                    KeyCode::Home => {
                        selected = 0;
                        self.overlay = Some(Overlay::Themes { selected });
                    }
                    KeyCode::End => {
                        selected = self.themes.len() - 1;
                        self.overlay = Some(Overlay::Themes { selected });
                    }
                    _ => self.overlay = Some(Overlay::Themes { selected }),
                },
            }
            return;
        }

        // Modo nodo: vista mínima. Se lee y se sale (F6); escribir no
        // tiene dónde ir porque no hay caja de entrada.
        if self.node_mode {
            match key.code {
                KeyCode::F(1) => self.overlay = Some(Overlay::Help),
                KeyCode::F(6) => self.exit_node(),
                KeyCode::Up => self.scroll_up(3),
                KeyCode::Down => self.scroll_down(3),
                KeyCode::PageUp => self.scroll_up(20),
                KeyCode::PageDown => self.scroll_down(20),
                KeyCode::Home if key.modifiers.contains(KeyModifiers::CONTROL) => {
                    self.scroll_up(usize::MAX / 2)
                }
                KeyCode::End if key.modifiers.contains(KeyModifiers::CONTROL) => {
                    self.scroll_bottom()
                }
                _ => {}
            }
            return;
        }

        match key.code {
            KeyCode::F(1) => self.overlay = Some(Overlay::Help),
            // F6 entra en modo nodo (con confirmación) o sale de él.
            KeyCode::F(6) => self.toggle_node(),
            KeyCode::Tab => self.panel = self.panel.next(),
            KeyCode::Enter => {
                if self.panel == Panel::Pares && !self.peers.is_empty() {
                    // Con el foco en Pares, intro abre el privado con el
                    // par seleccionado.
                    let idx = self.peer_sel.min(self.peers.len() - 1);
                    let id = self.peers[idx].id.clone();
                    self.open_dm(&id);
                } else {
                    self.send();
                }
            }
            KeyCode::Esc => {
                if !self.input.is_empty() {
                    self.input.clear();
                } else if self.active_dm.is_some() {
                    self.open_general();
                }
            }
            // Con el foco en un panel lateral, ↑↓ seleccionan ahí; en el
            // chat siguen desplazando la conversación.
            KeyCode::Up => match self.panel {
                Panel::Pares => self.move_peer(-1),
                Panel::Chat => self.scroll_up(3),
            },
            KeyCode::Down => match self.panel {
                Panel::Pares => self.move_peer(1),
                Panel::Chat => self.scroll_down(3),
            },
            KeyCode::PageUp => self.scroll_up(20),
            KeyCode::PageDown => self.scroll_down(20),
            KeyCode::Home if key.modifiers.contains(KeyModifiers::CONTROL) => {
                self.scroll_up(usize::MAX / 2)
            }
            KeyCode::End if key.modifiers.contains(KeyModifiers::CONTROL) => self.scroll_bottom(),
            KeyCode::Backspace => self.input.backspace(),
            KeyCode::Delete => self.input.delete(),
            KeyCode::Left => self.input.left(),
            KeyCode::Right => self.input.right(),
            KeyCode::Home => self.input.home(),
            KeyCode::End => self.input.end(),
            KeyCode::Char(c) => self.input.insert(c),
            _ => {}
        }
    }

    /// Envía lo que hay en la entrada (comando o mensaje).
    pub fn send(&mut self) {
        let text = self.input.as_str();
        self.input.clear();
        let text = text.trim().to_string();
        if text.is_empty() {
            return;
        }
        if text.starts_with('/') {
            match commands::parse(&text) {
                Some(cmd) => self.run_command(cmd),
                None => self.error("comando incompleto — /help"),
            }
        } else if let Some(id) = self.active_dm.clone() {
            let peer = self.peers.iter().find(|p| p.id == id).cloned();
            let name = peer
                .as_ref()
                .map(|p| p.nickname.clone())
                .unwrap_or_else(|| id.chars().take(8).collect());
            let Some(peer) = peer else {
                self.error(format!(
                    "sin enlace directo con {name}: los privados solo viajan a quien está cerca"
                ));
                return;
            };
            if !peer.can_private {
                self.error(format!(
                    "{name} usa una versión sin privados cifrados; pídele actualizar BlueBl"
                ));
                return;
            }
            if !peer.direct {
                self.error(format!(
                    "sin enlace directo con {name}: los privados solo viajan a quien está cerca"
                ));
                return;
            }
            self.panel = Panel::Chat;
            let line = ChatLine {
                time: now_hm(),
                kind: LineKind::Own,
                sender: self.nickname.clone(),
                text: text.clone(),
                mentions_me: false,
            };
            self.push_line(line);
            self.transmit_private(&peer, &text);
        } else {
            // Texto normal: al chat público #general.
            self.panel = Panel::Chat;
            let line = ChatLine {
                time: now_hm(),
                kind: LineKind::Own,
                sender: self.nickname.clone(),
                text: text.clone(),
                mentions_me: false,
            };
            self.push_line(line);
            self.transmit(&text);
        }
    }

    /// Cifra (X25519 + HKDF + ChaCha20-Poly1305) y transmite un privado
    /// SOLO por el enlace directo con ese peer. Nunca hay relevo.
    fn transmit_private(&mut self, peer: &Peer, text: &str) {
        use crate::net::{fragment_packet, NetCommand};
        use crate::proto::packet::msg_type;
        use crate::proto::Packet;

        let Some(net) = self.net.clone() else {
            return; // sin radio: el mensaje queda en pantalla
        };
        let Some(peer_id): Option<[u8; 8]> = hex::decode(&peer.id)
            .ok()
            .and_then(|v| v.try_into().ok())
        else {
            self.error("el peer ID de destino es ilegible");
            return;
        };
        let Some(noise): Option<[u8; 32]> = hex::decode(&peer.noise_public)
            .ok()
            .and_then(|v| v.try_into().ok())
        else {
            self.error("la clave pública del destino es ilegible");
            return;
        };
        let now = crate::proto::packet::now_millis();
        let mut nonce = [0u8; 12];
        rand::RngCore::fill_bytes(&mut rand::thread_rng(), &mut nonce);
        let envelope = match crate::private_chat::seal(
            &self.identity,
            &noise,
            &peer_id,
            &self.nickname,
            text,
            now,
            &nonce,
            None,
            true,
        ) {
            Ok(e) => e,
            Err(e) => {
                self.error(format!("no se pudo cifrar el privado: {e}"));
                return;
            }
        };
        let mut pkt = Packet::new(msg_type::MESSAGE, self.identity.peer_id(), envelope);
        pkt.timestamp = now;
        pkt.ttl = 1;
        pkt.recipient = Some(peer_id);
        if let Err(e) = pkt.sign(self.identity.signing_key()) {
            self.error(format!("no se pudo firmar el privado: {e}"));
            return;
        }
        let frames: Vec<Vec<u8>> = match fragment_packet(&pkt) {
            Ok(Some(frags)) => frags.iter().filter_map(|f| f.encode(true).ok()).collect(),
            Ok(None) => match pkt.encode(true) {
                Ok(b) => vec![b],
                Err(e) => {
                    self.error(format!("no se pudo codificar el privado: {e}"));
                    return;
                }
            },
            Err(e) => {
                self.error(format!("no se pudo preparar el privado: {e}"));
                return;
            }
        };
        if net
            .send(NetCommand::SendDirect {
                peer_hex: peer.id.clone(),
                packets: frames,
            })
            .is_err()
        {
            self.error("la radio no acepta el paquete");
        }
    }

    /// Apodos de la malla mencionados con `@apodo` en el texto (sin distinguir
    /// mayúsculas, en orden de aparición y sin repetir).
    fn mentions_in(&self, text: &str) -> Vec<String> {
        let mut found: Vec<String> = Vec::new();
        let bytes = text.as_bytes();
        let mut i = 0usize;
        while i < bytes.len() {
            if bytes[i] != b'@' {
                i += 1;
                continue;
            }
            // Evita correos y @pegados a otra palabra.
            if i > 0 {
                let prev = text[..i].chars().next_back().unwrap_or(' ');
                if prev.is_alphanumeric() || prev == '_' || prev == '.' || prev == '-' {
                    i += 1;
                    continue;
                }
            }
            let rest = &text[i + 1..];
            let token: String = rest
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_' || *c == '-')
                .collect();
            if token.is_empty() {
                i += 1;
                continue;
            }
            if let Some(peer) = self
                .peers
                .iter()
                .find(|p| p.nickname.eq_ignore_ascii_case(&token))
            {
                if !found
                    .iter()
                    .any(|m| m.eq_ignore_ascii_case(&peer.nickname))
                {
                    found.push(peer.nickname.clone());
                }
            }
            i += 1 + token.len();
        }
        found
    }

    /// Payload que se pone en el wire: texto plano si no hay menciones a
    /// alguien de la malla; `ChatMessage` binario con `mentions` si las hay.
    fn chat_payload(&self, text: &str) -> Vec<u8> {
        let mentions = self.mentions_in(text);
        if mentions.is_empty() {
            return text.as_bytes().to_vec();
        }
        let mut msg = crate::proto::ChatMessage::new(self.nickname.clone(), text);
        msg.mentions = mentions;
        msg.encode()
    }

    /// Codifica, firma y transmite un mensaje por la malla (si hay radio).
    ///
    /// Sin menciones sale como texto UTF-8 plano en broadcast, igual que la
    /// app de referencia. Con `@apodo` de alguien de la malla sale el
    /// `ChatMessage` binario con la lista `mentions`.
    fn transmit(&mut self, text: &str) {
        use crate::net::{fragment_packet, NetCommand};
        use crate::proto::packet::msg_type;
        use crate::proto::{Packet, BROADCAST};

        let Some(net) = self.net.clone() else {
            return; // sin radio: el mensaje se quedó en pantalla
        };

        let payload = self.chat_payload(text);
        let mut pkt = Packet::new(
            msg_type::MESSAGE,
            self.identity.peer_id(),
            payload,
        );
        pkt.recipient = Some(BROADCAST);
        if let Err(e) = pkt.sign(self.identity.signing_key()) {
            self.error(format!("no se pudo firmar: {e}"));
            return;
        }

        let sent = match fragment_packet(&pkt) {
            Ok(Some(frags)) => frags
                .into_iter()
                .filter_map(|f| f.encode(true).ok())
                .all(|b| net.send(NetCommand::SendPacket(b)).is_ok()),
            Ok(None) => pkt
                .encode(true)
                .map(|b| net.send(NetCommand::SendPacket(b)).is_ok())
                .unwrap_or(false),
            Err(e) => {
                self.error(format!("no se pudo enviar: {e}"));
                return;
            }
        };
        if !sent && self.net.is_some() {
            self.error("la radio no acepta el paquete");
        }
    }

    fn run_command(&mut self, cmd: Command) {
        match cmd {
            Command::Help => self.overlay = Some(Overlay::Help),
            Command::Quit => self.running = false,
            Command::Nick(new) => {
                if new.is_empty() {
                    self.system(format!(
                        "tu apodo es {} — cámbialo con /nick NUEVO",
                        self.nickname
                    ));
                    return;
                }
                let old = std::mem::replace(&mut self.nickname, new.clone());
                self.config.nick = new.clone();
                self.config.save();
                if let Some(net) = self.net.clone() {
                    let _ = net.send(crate::net::NetCommand::SetNickname(new.clone()));
                }
                self.system(format!("{old} ahora es {new}"));
            }
            Command::Me(action) => {
                if action.is_empty() {
                    self.error("uso: /me acción");
                    return;
                }
                self.push_line(ChatLine {
                    time: now_hm(),
                    kind: LineKind::Action,
                    sender: self.nickname.clone(),
                    text: action,
                    mentions_me: false,
                });
            }
            Command::Who | Command::Peers => {
                if self.peers.is_empty() {
                    self.system("malla vacía: aún no hay nadie cerca");
                } else {
                    let names: Vec<String> = self
                        .peers
                        .iter()
                        .map(|p| {
                            let star = if p.verified { "★ " } else { "" };
                            format!("{star}{} ({})", p.nickname, &p.id[..8])
                        })
                        .collect();
                    self.system(format!(
                        "{} en la malla: {}",
                        self.peers.len(),
                        names.join(" · ")
                    ));
                }
            }
            Command::Theme(None) => {
                self.overlay = Some(Overlay::Themes {
                    selected: self.theme_idx,
                });
            }
            Command::Theme(Some(id)) => match themes::find(&id) {
                Some(t) => {
                    self.theme_idx = self.themes.iter().position(|x| x.id == t.id).unwrap();
                    self.config.theme = t.id.to_string();
                    self.config.save();
                    self.system(format!("tema: {}", t.name));
                }
                None => self.error(format!("tema desconocido: {id} — /theme")),
            },
            Command::Density(name) => match Density::parse(&name) {
                Some(d) => {
                    self.density = d;
                    self.config.density = d.name().to_string();
                    self.config.save();
                    self.system(format!(
                        "densidad: {} (la fuente se cambia en tu terminal)",
                        d.name()
                    ));
                }
                None => self.error("uso: /density compacto|comodo|grande"),
            },
            Command::Clear => {
                let ch = self.channel().to_string();
                if let Some(list) = self.messages.get_mut(&ch) {
                    list.clear();
                }
                self.scroll = 0;
            }
            Command::Deps => {
                for line in crate::deps::report() {
                    if line.starts_with(' ') {
                        self.system(line);
                    } else if line.contains("✗") {
                        self.error(line);
                    } else {
                        self.system(line);
                    }
                }
            }
            Command::Pair => {
                let ts = now_unix();
                let mut nonce = [0u8; 16];
                rand::RngCore::fill_bytes(&mut rand::thread_rng(), &mut nonce);
                let url =
                    crate::pairing::build_verify_url(&self.identity, &self.nickname, ts, &nonce);
                let qr = qr_lines(&url);
                if qr.is_empty() {
                    self.error("no se pudo dibujar el QR — copia la URL de abajo");
                } else {
                    self.system("QR listo: escanéalo con la app (dura 5 min)");
                }
                self.print_fingerprint(None);
                self.system(format!("tu QR: {url}"));
                self.overlay = Some(Overlay::Pair { code: url, qr });
            }
            Command::Accept(raw) => {
                let raw = raw.trim();
                if raw.is_empty() {
                    self.error("uso: /accept APODO · /accept BB1|… · /accept bitchat://verify?…");
                    return;
                }
                // Tres formas de dar de alta: apodo de un par en la malla
                // (huella ya comparada a ojo), código BB1 o QR de la app.
                let parsed: Result<Contact, String> = if raw.starts_with("bitchat://") {
                    crate::pairing::parse_verify_url(raw, now_unix()).map(|s| Contact {
                        id: s.id,
                        nickname: s.nickname,
                        noise_public: s.noise_public,
                        signing_public: s.signing_public,
                    })
                } else if raw.starts_with("BB1|") {
                    parse_pair_code(raw)
                } else {
                    self.peers
                        .iter()
                        .find(|p| p.nickname.eq_ignore_ascii_case(raw))
                        .map(|p| Contact {
                            id: p.id.clone(),
                            nickname: p.nickname.clone(),
                            noise_public: p.noise_public.clone(),
                            signing_public: p.signing_public.clone(),
                        })
                        .ok_or_else(|| {
                            format!("no veo a «{raw}» en la malla — prueba /fp {raw} o /who")
                        })
                };
                match parsed {
                    Ok(c) => {
                        let id = c.id.clone();
                        let msg = if self.contacts.contains_key(&id) {
                            format!("★ {} ya era tu contacto", c.nickname)
                        } else {
                            format!("★ {} añadido a contactos verificados", c.nickname)
                        };
                        self.contacts.insert(id.clone(), c);
                        save_contacts(&self.config, &self.contacts);
                        if let Some(p) = self.peers.iter_mut().find(|p| p.id == id) {
                            p.verified = true;
                        }
                        self.system(msg);
                    }
                    Err(e) => self.error(format!("contacto rechazado: {e}")),
                }
            }
            Command::Fp(nick) => {
                self.print_fingerprint(nick.as_deref());
            }
            Command::Dm(target) => {
                let t = target.trim();
                if t.is_empty() {
                    self.error("uso: /dm APODO");
                    return;
                }
                let lower = t.to_lowercase();
                let found = self
                    .peers
                    .iter()
                    .find(|p| {
                        p.nickname.eq_ignore_ascii_case(t)
                            || p.id == lower
                            || (lower.len() >= 4 && p.id.starts_with(&lower))
                    })
                    .map(|p| p.id.clone());
                match found {
                    Some(id) => self.open_dm(&id),
                    None => self.error(format!("no veo a «{t}» en la malla — prueba /who")),
                }
            }
            Command::General => self.open_general(),
            Command::Nodo => self.toggle_node(),
            Command::Unknown(name) => {
                self.error(format!("comando desconocido: /{name} — prueba /help"));
            }
        }
    }

    /// Pide confirmación para entrar en modo nodo (o sale directo si ya
    /// está activo). La confirmación explica lo que hace y lo que no.
    fn toggle_node(&mut self) {
        if self.node_mode {
            self.exit_node();
        } else {
            self.overlay = Some(Overlay::Nodo);
        }
    }

    /// Activa el modo nodo: la radio sigue reenviando paquetes (flood con
    /// TTL y dedup) y la interfaz se queda en vista mínima.
    fn enter_node(&mut self) {
        if self.node_mode {
            return;
        }
        self.node_mode = true;
        self.overlay = None;
        self.input.clear();
        self.system("modo nodo ACTIVADO: este equipo reenvía los paquetes");
        self.system("que pasan por él, así la malla llega más lejos.");
        self.system("sólo se reenvía el chat público en difusión: no hay");
        self.system("mensajes dirigidos ni privados que reenviar.");
        self.system("pulsa F6 para salir del modo nodo.");
        self.status = "modo nodo: reenviando".into();
    }

    /// Vuelve al modo chat normal.
    fn exit_node(&mut self) {
        if !self.node_mode {
            return;
        }
        self.node_mode = false;
        self.system("modo nodo desactivado — vuelves al chat.");
        self.status = "anunciando en la malla".into();
    }
}

/// ¿La lista de menciones incluye el apodo de este equipo?
fn mentions_me(mentions: &[String], my_nick: &str) -> bool {
    let mine = my_nick.trim().to_lowercase();
    !mine.is_empty()
        && mentions
            .iter()
            .any(|m| m.trim().to_lowercase() == mine)
}

/// Hora local como "HH:MM".
pub fn now_hm() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    // UTC fiable en cualquier plataforma; el ajuste lo pone el terminal.
    format!("{:02}:{:02}", (secs / 3600) % 24, (secs / 60) % 60)
}

/// Segundos Unix (para la frescura del QR de emparejamiento).
fn now_unix() -> i64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Ruta del archivo de contactos (hermano del config y de la identidad).
fn contacts_path(config: &Config) -> std::path::PathBuf {
    config.identity_path().with_file_name("contacts")
}

/// Carga los contactos: una línea `id|nick|noise|signing` por contacto.
fn load_contacts(config: &Config) -> HashMap<String, Contact> {
    let mut out = HashMap::new();
    let Ok(text) = std::fs::read_to_string(contacts_path(config)) else {
        return out;
    };
    for line in text.lines() {
        let parts: Vec<&str> = line.split('|').collect();
        if parts.len() == 4 && parts[0].len() == 16 {
            out.insert(
                parts[0].to_string(),
                Contact {
                    id: parts[0].to_string(),
                    nickname: parts[1].to_string(),
                    noise_public: parts[2].to_string(),
                    signing_public: parts[3].to_string(),
                },
            );
        }
    }
    out
}

/// Reescribe el archivo de contactos completo (es pequeño).
fn save_contacts(config: &Config, contacts: &HashMap<String, Contact>) {
    let path = contacts_path(config);
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let mut body = String::from("# contactos verificados de BlueBl\n");
    for c in contacts.values() {
        body.push_str(&format!(
            "{}|{}|{}|{}\n",
            c.id, c.nickname, c.noise_public, c.signing_public
        ));
    }
    let _ = std::fs::write(path, body);
}

/// Validación de un código BB1: el id debe derivar de la clave pública
/// ruidosa (la misma regla canónica que el announce).
fn parse_pair_code(raw: &str) -> Result<Contact, String> {
    let code = raw.trim();
    let parts: Vec<&str> = code.split('|').collect();
    if parts.len() != 5 || parts[0] != "BB1" {
        return Err("no es un código BlueBl (empieza por BB1|)".into());
    }
    if parts[2].len() != 64 || parts[3].len() != 64 {
        return Err("las claves del código tienen un tamaño inválido".into());
    }
    let noise: [u8; 32] = hex::decode(parts[2])
        .map_err(|_| "clave pública ilegible".to_string())?
        .try_into()
        .map_err(|_| "clave pública con tamaño distinto de 32 bytes".to_string())?;
    let _: [u8; 32] = hex::decode(parts[3])
        .map_err(|_| "clave de firma ilegible".to_string())?
        .try_into()
        .map_err(|_| "clave de firma con tamaño distinto de 32 bytes".to_string())?;
    if !crate::identity::matches_claimed_peer_id(parts[1], &noise) {
        return Err("el id no corresponde a esa clave pública".into());
    }
    if parts[4].is_empty() {
        return Err("el código no trae apodo".into());
    }
    Ok(Contact {
        id: parts[1].to_string(),
        nickname: parts[4].to_string(),
        noise_public: parts[2].to_string(),
        signing_public: parts[3].to_string(),
    })
}

/// Dibuja un QR como bloques Unicode para el overlay. Corrección de
/// error baja (L): la URL de la app es larga y menos redundancia = menos
/// módulos = cabe en la terminal.
fn qr_lines(data: &str) -> Vec<String> {
    let Ok(qr) = qrcode::QrCode::with_error_correction_level(data.as_bytes(), qrcode::EcLevel::L)
    else {
        return Vec::new();
    };
    qr.render::<qrcode::render::unicode::Dense1x2>()
        .quiet_zone(true)
        .build()
        .split('\n')
        .map(str::to_string)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;

    fn test_app() -> (App, std::sync::mpsc::Sender<MeshEvent>) {
        let (tx, rx) = channel();
        // Subdirectorio propio: los tests no pisan la config real ni se
        // pisan entre sí al persistir identidad/contactos.
        let cfg = Config {
            nick: "prueba".into(),
            path: Some(
                std::env::temp_dir()
                    .join(format!("bluebl-tests-{}", std::process::id()))
                    .join("config"),
            ),
            ..Config::default()
        };
        (App::new(cfg, rx, Identity::generate()), tx)
    }

    #[test]
    fn arranca_en_el_general_con_bienvenida() {
        let (app, _tx) = test_app();
        assert_eq!(app.channel(), "#general");
        assert_eq!(app.nickname, "prueba");
        assert!(!app.lines().is_empty());
    }

    #[test]
    fn densidad_parseada() {
        assert_eq!(Density::parse("compacto"), Some(Density::Compacto));
        assert_eq!(Density::parse("Comodo"), Some(Density::Comodo));
        assert_eq!(Density::parse("grande"), Some(Density::Grande));
        assert_eq!(Density::parse("gigante"), None);
        assert_eq!(Density::Comodo.input_height(), 3);
    }

    #[test]
    fn enviar_texto_y_comandos() {
        let (mut app, _tx) = test_app();
        app.input.insert('h');
        app.input.insert('o');
        app.input.insert('l');
        app.input.insert('a');
        app.send();
        let last = app.lines().last().unwrap();
        assert_eq!(last.kind, LineKind::Own);
        assert_eq!(last.text, "hola");

        for c in "/nick luna".chars() {
            app.input.insert(c);
        }
        app.send();
        assert_eq!(app.nickname, "luna");
    }

    #[test]
    fn join_y_part_no_existen() {
        let (mut app, _tx) = test_app();
        for c in "/join neon".chars() {
            app.input.insert(c);
        }
        app.send();
        // No es un canal ni un error silencioso: comando desconocido.
        assert_eq!(app.lines().last().unwrap().kind, LineKind::Error);
        assert_eq!(app.channel(), "#general");
    }

    #[test]
    fn tema_por_comando() {
        let (mut app, _tx) = test_app();
        for c in "/theme dracula".chars() {
            app.input.insert(c);
        }
        app.send();
        assert_eq!(app.theme().id, "dracula");
    }

    #[test]
    fn teclas_de_entrada_utf8() {
        let mut input = Input::default();
        for c in "ñandú".chars() {
            input.insert(c);
        }
        assert_eq!(input.as_str(), "ñandú");
        input.backspace();
        assert_eq!(input.as_str(), "ñand");
        input.home();
        input.delete();
        assert_eq!(input.as_str(), "and");
    }

    #[test]
    fn atajos_de_teclado() {
        let (mut app, _tx) = test_app();
        // ctrl+W: quién está en la malla.
        app.on_key(KeyEvent::new(KeyCode::Char('w'), KeyModifiers::CONTROL));
        assert!(app.lines().iter().any(|l| l.text.contains("malla vacía")));
        // ctrl+F: la huella propia, para comparar con el teléfono.
        app.on_key(KeyEvent::new(KeyCode::Char('f'), KeyModifiers::CONTROL));
        assert!(app.lines().iter().any(|l| l.text.contains("tu huella")));
        // ctrl+L: limpia el chat.
        app.on_key(KeyEvent::new(KeyCode::Char('l'), KeyModifiers::CONTROL));
        assert!(app.lines().is_empty());
        // ctrl+P: QR de emparejamiento.
        app.on_key(KeyEvent::new(KeyCode::Char('p'), KeyModifiers::CONTROL));
        assert!(matches!(app.overlay, Some(Overlay::Pair { .. })));
        // F1 y ctrl+H: ayuda (los overlays se cierran con esc antes).
        app.on_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        assert!(app.overlay.is_none());
        app.on_key(KeyEvent::new(KeyCode::F(1), KeyModifiers::NONE));
        assert!(matches!(app.overlay, Some(Overlay::Help)));
        app.overlay = None;
        app.on_key(KeyEvent::new(KeyCode::Char('h'), KeyModifiers::CONTROL));
        assert!(matches!(app.overlay, Some(Overlay::Help)));
        // ctrl+Q: salir.
        app.on_key(KeyEvent::new(KeyCode::Char('q'), KeyModifiers::CONTROL));
        assert!(!app.running);
    }

    #[test]
    fn eventos_de_malla_llegan_al_chat() {
        let (mut app, tx) = test_app();
        tx.send(MeshEvent::PeerJoined {
            id: "aabbccdd00112233".into(),
            nickname: "luna".into(),
            noise_public: String::new(),
            signing_public: String::new(),
            can_private: true,
        })
        .unwrap();
        tx.send(MeshEvent::Message {
            from: "luna".into(),
            nick: None,
            channel: None,
            text: "¿alguien ahí?".into(),
            mentions: vec![],
        })
        .unwrap();
        app.drain_mesh();
        assert_eq!(app.peers.len(), 1);
        let last = app.lines().last().unwrap();
        assert_eq!(last.kind, LineKind::Peer);
        assert_eq!(last.text, "¿alguien ahí?");
    }

    #[test]
    fn mensaje_resuelve_apodo_del_announce() {
        let (mut app, tx) = test_app();
        tx.send(MeshEvent::PeerJoined {
            id: "aabbccdd00112233".into(),
            nickname: "luna".into(),
            noise_public: String::new(),
            signing_public: String::new(),
            can_private: true,
        })
        .unwrap();
        // El announce está validado por clave pública: manda sobre lo que
        // el payload declare.
        tx.send(MeshEvent::Message {
            from: "aabbccdd00112233".into(),
            nick: Some("otro_apodo".into()),
            channel: None,
            text: "hola".into(),
            mentions: vec![],
        })
        .unwrap();
        app.drain_mesh();
        assert_eq!(app.lines().last().unwrap().sender, "luna");
    }

    #[test]
    fn broadcast_publico_va_a_general() {
        let (mut app, tx) = test_app();
        tx.send(MeshEvent::Message {
            from: "1122334455667788".into(),
            nick: Some("luna".into()),
            channel: None,
            text: "para todos".into(),
            mentions: vec![],
        })
        .unwrap();
        app.drain_mesh();

        let gen = app.messages.get("#general").expect("broadcast en #general");
        assert_eq!(gen.last().unwrap().text, "para todos");
    }

    #[test]
    fn canal_entrante_no_se_muestra() {
        // Sólo #general: un mensaje de otro canal no se pinta en ningún
        // sitio (nunca se cuela en el general).
        let (mut app, tx) = test_app();
        tx.send(MeshEvent::Message {
            from: "1122334455667788".into(),
            nick: Some("luna".into()),
            channel: Some("#soporte".into()),
            text: "¿hay alguien?".into(),
            mentions: vec![],
        })
        .unwrap();
        app.drain_mesh();
        assert_eq!(app.messages.len(), 1, "sólo puede existir #general");
        assert!(app
            .messages
            .get("#general")
            .unwrap()
            .iter()
            .all(|l| l.text != "¿hay alguien?"));
    }

    #[test]
    fn mensaje_plano_round_trip() {
        // El camino exacto de lo que transmitimos hoy: payload UTF-8 plano
        // en broadcast, igual que la app de referencia.
        use crate::proto::packet::msg_type;
        use crate::proto::{Packet, BROADCAST};
        let id = Identity::generate();
        let mut pkt = Packet::new(
            msg_type::MESSAGE,
            id.peer_id(),
            "hola a todos".as_bytes().to_vec(),
        );
        pkt.recipient = Some(BROADCAST);
        pkt.sign(id.signing_key()).unwrap();
        let bytes = pkt.encode(true).unwrap();

        let dec = Packet::decode(&bytes).expect("el receptor debe leer el packet");
        assert_eq!(dec.recipient, Some(BROADCAST));
        assert_eq!(String::from_utf8_lossy(&dec.payload), "hola a todos");
    }

    #[test]
    fn eco_propio_no_se_duplica() {
        let (mut app, tx) = test_app();
        let mine = app.peer_id_hex();
        tx.send(MeshEvent::Message {
            from: mine,
            nick: Some(app.nickname.clone()),
            channel: None,
            text: "hola".into(),
            mentions: vec![],
        })
        .unwrap();
        app.drain_mesh();
        assert!(app.lines().iter().all(|l| l.text != "hola"));
    }

    #[test]
    fn foco_en_pares_selecciona_y_en_chat_desplaza() {
        let (mut app, _tx) = test_app();
        app.panel = Panel::Pares;
        app.on_key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
        app.on_key(KeyEvent::new(KeyCode::Up, KeyModifiers::NONE));
        // En el chat, ↑↓ siguen desplazando la conversación.
        app.panel = Panel::Chat;
        app.system("una");
        app.system("dos");
        app.on_key(KeyEvent::new(KeyCode::Up, KeyModifiers::NONE));
        assert!(app.scroll > 0, "↑ debe desplazar la conversación");
        // Tab alterna entre los dos paneles.
        app.on_key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
        assert_eq!(app.panel, Panel::Pares);
        app.on_key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
        assert_eq!(app.panel, Panel::Chat);
    }

    #[test]
    fn escribir_con_foco_en_pares_va_al_general() {
        let (mut app, tx) = test_app();
        tx.send(MeshEvent::PeerJoined {
            id: "aabbccdd00112233".into(),
            nickname: "luna".into(),
            noise_public: String::new(),
            signing_public: String::new(),
            can_private: true,
        })
        .unwrap();
        app.drain_mesh();

        app.panel = Panel::Pares;
        for c in "hola a todos".chars() {
            app.input.insert(c);
        }
        app.send();

        // Sin MDs: el texto va al general y el foco vuelve al chat.
        assert_eq!(app.channel(), "#general");
        assert_eq!(app.panel, Panel::Chat);
        let last = app.lines().last().unwrap();
        assert_eq!(last.kind, LineKind::Own);
        assert_eq!(last.text, "hola a todos");
    }

    #[test]
    fn md_entrante_no_se_muestra() {
        let (mut app, tx) = test_app();
        tx.send(MeshEvent::PeerJoined {
            id: "aabbccdd00112233".into(),
            nickname: "luna".into(),
            noise_public: String::new(),
            signing_public: String::new(),
            can_private: true,
        })
        .unwrap();
        tx.send(MeshEvent::Message {
            from: "aabbccdd00112233".into(),
            nick: Some("luna".into()),
            channel: Some("@dm".into()),
            text: "para tus ojos solos".into(),
            mentions: vec![],
        })
        .unwrap();
        app.drain_mesh();

        // Ni se abre un canal "@luna" ni se cuela en el general.
        assert_eq!(app.messages.len(), 1, "sólo puede existir #general");
        assert!(app
            .messages
            .get("#general")
            .unwrap()
            .iter()
            .all(|l| l.text != "para tus ojos solos"));
    }

    #[test]
    fn msg_ya_no_es_un_comando() {
        let (mut app, _tx) = test_app();
        for c in "/msg luna ¿por aquí?".chars() {
            app.input.insert(c);
        }
        app.send();
        assert_eq!(app.channel(), "#general");
        assert_eq!(app.lines().last().unwrap().kind, LineKind::Error);
    }

    /// Código de un "otro" node, como lo produciría /pair.
    fn codigo_de_otros(nick: &str) -> String {
        let other = Identity::generate();
        format!(
            "BB1|{}|{}|{}|{}",
            hex::encode(other.peer_id()),
            hex::encode(other.noise_public()),
            hex::encode(other.signing_public()),
            nick
        )
    }

    #[test]
    fn pair_genera_qr_de_bitchat() {
        let (mut app, _tx) = test_app();
        app.run_command(Command::Pair);
        let Some(Overlay::Pair { code, qr }) = &app.overlay else {
            panic!("debería abrirse el overlay de emparejamiento");
        };
        assert!(code.starts_with("bitchat://verify?"));
        assert!(!qr.is_empty(), "el QR debe dibujarse");
        // El QR es el nuestro y la app podría leerlo: firma válida, id
        // derivado de la clave y frescura en ventana.
        let sc = crate::pairing::parse_verify_url(code, now_unix()).expect("QR propio legible");
        assert_eq!(sc.id, app.peer_id_hex());
        // Y la huella impresa es la de nuestra clave pública Noise.
        let fp = crate::pairing::fingerprint(&app.identity.noise_public());
        assert!(crate::pairing::format_fingerprint(&fp)
            .lines()
            .all(|l| app.lines().iter().any(|line| line.text.contains(l))));
    }

    #[test]
    fn accept_por_apodo_de_un_par_en_la_malla() {
        let (mut app, tx) = test_app();
        let other = Identity::generate();
        tx.send(MeshEvent::PeerJoined {
            id: hex::encode(other.peer_id()),
            nickname: "luna".into(),
            noise_public: hex::encode(other.noise_public()),
            signing_public: hex::encode(other.signing_public()),
            can_private: true,
        })
        .unwrap();
        app.drain_mesh();

        app.run_command(Command::Accept("luna".into()));
        assert_eq!(app.contacts.len(), 1);
        let c = app.contacts.values().next().unwrap();
        assert_eq!(c.noise_public, hex::encode(other.noise_public()));
        assert!(app.peers[0].verified);

        // Apodo desconocido: no inventa contactos.
        app.run_command(Command::Accept("nadie".into()));
        assert_eq!(app.contacts.len(), 1);
        let _ = std::fs::remove_file(app.config.identity_path().with_file_name("contacts"));
    }

    #[test]
    fn fp_de_un_par_es_su_announce() {
        let (mut app, tx) = test_app();
        let other = Identity::generate();
        tx.send(MeshEvent::PeerJoined {
            id: hex::encode(other.peer_id()),
            nickname: "luna".into(),
            noise_public: hex::encode(other.noise_public()),
            signing_public: hex::encode(other.signing_public()),
            can_private: true,
        })
        .unwrap();
        app.drain_mesh();

        app.run_command(Command::Fp(Some("luna".into())));
        let expected =
            crate::pairing::format_fingerprint(&crate::pairing::fingerprint(&other.noise_public()));
        let head = format!("huella de luna ({}):", &hex::encode(other.peer_id())[..8]);
        assert!(app.lines().iter().any(|l| l.text == head));
        for line in expected.lines() {
            let shown = format!("  {line}");
            assert!(
                app.lines().iter().any(|l| l.text == shown),
                "falta la línea {shown:?}"
            );
        }

        // La nuestra también se muestra sin argumentos.
        app.run_command(Command::Fp(None));
        let mine = crate::pairing::format_fingerprint(&crate::pairing::fingerprint(
            &app.identity.noise_public(),
        ));
        for line in mine.lines() {
            let shown = format!("  {line}");
            assert!(app.lines().iter().any(|l| l.text == shown));
        }
    }

    #[test]
    fn accept_verifica_y_marca_contacto() {
        let (mut app, tx) = test_app();
        let code = codigo_de_otros("luna");
        app.run_command(Command::Accept(code.clone()));
        assert_eq!(app.contacts.len(), 1);

        // El par en la malla queda marcado con ★ sólo si sus claves del
        // announce coinciden con las del código.
        let parts: Vec<&str> = code.split('|').collect();
        tx.send(MeshEvent::PeerJoined {
            id: parts[1].to_string(),
            nickname: "luna".into(),
            noise_public: parts[2].to_string(),
            signing_public: parts[3].to_string(),
            can_private: true,
        })
        .unwrap();
        app.drain_mesh();
        assert!(app.peers[0].verified, "claves coincidentes → ★");

        // Un announce con otras claves (mismo id) NO es tu contacto.
        tx.send(MeshEvent::PeerJoined {
            id: parts[1].to_string(),
            nickname: "luna".into(),
            noise_public: "00".repeat(32),
            signing_public: "11".repeat(32),
            can_private: true,
        })
        .unwrap();
        app.drain_mesh();
        assert!(!app.peers[0].verified, "claves distintas → no ★");

        // Un código falsificado (id que no deriva de la clave) no entra.
        let bad = codigo_de_otros("estafa");
        let mut parts: Vec<String> = bad.split('|').map(str::to_string).collect();
        parts[1] = "0000000000000000".into();
        app.run_command(Command::Accept(parts.join("|")));
        assert_eq!(app.contacts.len(), 1);

        // No dejamos contactos de prueba en /tmp.
        let _ = std::fs::remove_file(app.config.identity_path().with_file_name("contacts"));
    }

    #[test]
    fn scroll_limitado() {
        let (mut app, _tx) = test_app();
        app.scroll_up(1000);
        assert_eq!(app.scroll, 0); // sólo hay1 línea
        app.system("otra");
        app.scroll_up(1000);
        assert_eq!(app.scroll, 1);
        app.scroll_down(100);
        assert_eq!(app.scroll, 0);
    }

    #[test]
    fn f6_pide_confirmacion_antes_de_activar_el_nodo() {
        let (mut app, _tx) = test_app();
        app.on_key(KeyEvent::new(KeyCode::F(6), KeyModifiers::NONE));
        assert!(matches!(app.overlay, Some(Overlay::Nodo)));
        assert!(!app.node_mode, "sin confirmar no se activa");
    }

    #[test]
    fn intro_activa_el_nodo_y_esc_lo_deja_como_estaba() {
        let (mut app, _tx) = test_app();
        app.on_key(KeyEvent::new(KeyCode::F(6), KeyModifiers::NONE));
        app.on_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        assert!(app.node_mode);
        assert!(app.overlay.is_none());

        // F6 de nuevo: sale directo, sin confirmación.
        app.on_key(KeyEvent::new(KeyCode::F(6), KeyModifiers::NONE));
        assert!(!app.node_mode);
    }

    #[test]
    fn esc_en_la_confirmacion_no_activa_nada() {
        let (mut app, _tx) = test_app();
        app.on_key(KeyEvent::new(KeyCode::F(6), KeyModifiers::NONE));
        app.on_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        assert!(!app.node_mode);
        assert!(app.overlay.is_none());
    }

    #[test]
    fn comando_nodo_por_barra() {
        let (mut app, _tx) = test_app();
        for c in "/nodo".chars() {
            app.input.insert(c);
        }
        app.send();
        assert!(matches!(app.overlay, Some(Overlay::Nodo)));
        app.on_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        assert!(app.node_mode);
    }

    #[test]
    fn en_el_nodo_no_se_escribe_nada() {
        let (mut app, _tx) = test_app();
        app.on_key(KeyEvent::new(KeyCode::F(6), KeyModifiers::NONE));
        app.on_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        let antes = app.lines().len();
        // Ni letras ni intro escriben: no hay caja de escritura.
        app.on_key(KeyEvent::new(KeyCode::Char('h'), KeyModifiers::NONE));
        app.on_key(KeyEvent::new(KeyCode::Char('i'), KeyModifiers::NONE));
        app.on_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        assert!(app.input.as_str().is_empty());
        // No se coló ningún mensaje nuevo en el chat.
        assert_eq!(app.lines().len(), antes);
        // Y se puede salir con F6.
        app.on_key(KeyEvent::new(KeyCode::F(6), KeyModifiers::NONE));
        assert!(!app.node_mode);
    }

    #[test]
    fn el_nodo_explica_lo_que_hace_y_lo_que_no() {
        let (mut app, _tx) = test_app();
        app.on_key(KeyEvent::new(KeyCode::F(6), KeyModifiers::NONE));
        app.on_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        let texto: String = app.lines().iter().map(|l| l.text.clone()).collect();
        assert!(texto.contains("reenvía"), "dice que reenvía: {texto}");
        assert!(
            texto.contains("público") || texto.contains("difusión"),
            "aclara que es el chat público: {texto}"
        );
        assert!(
            texto.contains("dirigidos") || texto.contains("privados"),
            "dice que no reenvía privados: {texto}"
        );
    }

    #[test]
    fn mencion_entrante_marca_la_linea_si_es_para_mi() {
        let (mut app, tx) = test_app();
        tx.send(MeshEvent::PeerJoined {
            id: "aabbccdd00112233".into(),
            nickname: "luna".into(),
            noise_public: String::new(),
            signing_public: String::new(),
            can_private: true,
        })
        .unwrap();
        app.drain_mesh();
        tx.send(MeshEvent::Message {
            from: "aabbccdd00112233".into(),
            nick: Some("luna".into()),
            channel: None,
            text: "hola @prueba".into(),
            mentions: vec!["PRUEBA".into()],
        })
        .unwrap();
        tx.send(MeshEvent::Message {
            from: "aabbccdd00112233".into(),
            nick: Some("luna".into()),
            channel: None,
            text: "hola @otra".into(),
            mentions: vec!["otra".into()],
        })
        .unwrap();
        app.drain_mesh();
        let peer_lines: Vec<&ChatLine> = app
            .lines()
            .iter()
            .filter(|l| l.kind == LineKind::Peer)
            .collect();
        assert_eq!(peer_lines.len(), 2);
        assert!(peer_lines[0].mentions_me);
        assert!(!peer_lines[1].mentions_me);
    }

    #[test]
    fn enviar_mencion_empaca_chatmessage_binario() {
        let (mut app, tx) = test_app();
        tx.send(MeshEvent::PeerJoined {
            id: "aabbccdd00112233".into(),
            nickname: "Luna".into(),
            noise_public: String::new(),
            signing_public: String::new(),
            can_private: true,
        })
        .unwrap();
        app.drain_mesh();

        // Sin @ a alguien de la malla: texto plano como siempre.
        assert_eq!(app.chat_payload("hola a todos"), b"hola a todos".to_vec());
        // @ a alguien que no está: tampoco es mención.
        assert_eq!(app.chat_payload("hola @nadie"), b"hola @nadie".to_vec());
        // Correo o @pegado a palabra: no cuenta.
        assert_eq!(app.chat_payload("correo@luna"), b"correo@luna".to_vec());

        let payload = app.chat_payload("hola @luna y otra vez @LUNA, @nadie!");
        let msg = crate::proto::ChatMessage::decode(&payload).unwrap();
        assert_eq!(msg.sender, "prueba");
        assert_eq!(msg.content, "hola @luna y otra vez @LUNA, @nadie!");
        assert_eq!(msg.mentions, vec!["Luna".to_string()]);
    }

    fn joined(app: &mut App, tx: &std::sync::mpsc::Sender<MeshEvent>, id: &str, nick: &str, can_private: bool) {
        tx.send(MeshEvent::PeerJoined {
            id: id.into(),
            nickname: nick.into(),
            noise_public: "aa".repeat(32),
            signing_public: "bb".repeat(32),
            can_private,
        })
        .unwrap();
        app.drain_mesh();
    }

    #[test]
    fn privado_recibido_va_a_su_hilo_y_no_al_general() {
        let (mut app, tx) = test_app();
        joined(&mut app, &tx, "aabbccdd00112233", "luna", true);
        tx.send(MeshEvent::PrivateMessage {
            from: "aabbccdd00112233".into(),
            nick: Some("luna".into()),
            text: "secreto uno".into(),
        })
        .unwrap();
        app.drain_mesh();
        // En general no aparece el texto, solo un aviso.
        assert!(app.lines().iter().all(|l| l.text != "secreto uno"));
        assert!(app
            .lines()
            .iter()
            .any(|l| l.kind == LineKind::System && l.text.contains("privado nuevo")));
        // /dm luna abre el hilo y ahí está el mensaje.
        for c in "/dm luna".chars() {
            app.input.insert(c);
        }
        app.send();
        assert_eq!(app.active_dm.as_deref(), Some("aabbccdd00112233"));
        assert!(app.lines().iter().any(|l| l.kind == LineKind::Peer && l.text == "secreto uno"));
        // Esc con la entrada vacía vuelve a #general.
        app.on_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        assert_eq!(app.active_dm, None);
        assert_eq!(app.channel_key(), "#general");
    }

    #[test]
    fn privado_sin_enlace_directo_se_rechaza() {
        let (mut app, tx) = test_app();
        joined(&mut app, &tx, "aabbccdd00112233", "luna", true);
        for c in "/dm luna".chars() {
            app.input.insert(c);
        }
        app.send();
        assert_eq!(app.active_dm.as_deref(), Some("aabbccdd00112233"));
        assert!(app.lines().iter().any(|l| l.kind == LineKind::Error && l.text.contains("sin enlace directo")));

        for c in "hola".chars() {
            app.input.insert(c);
        }
        app.send();
        assert!(!app.lines().iter().any(|l| l.kind == LineKind::Own && l.text == "hola"));
        assert!(app.lines().iter().any(|l| l.kind == LineKind::Error && l.text.contains("sin enlace directo")));

        // Llega el enlace directo: ahora sí se envía (sin radio queda local).
        tx.send(MeshEvent::DirectLink {
            id: "aabbccdd00112233".into(),
            direct: true,
        })
        .unwrap();
        app.drain_mesh();
        assert!(app.peers[0].direct);
        for c in "hola".chars() {
            app.input.insert(c);
        }
        app.send();
        assert!(app.lines().iter().any(|l| l.kind == LineKind::Own && l.text == "hola"));
        // El general sigue sin ese mensaje.
        assert!(app.messages.get(GENERAL).unwrap().iter().all(|l| l.text != "hola"));
    }

    #[test]
    fn privado_requiere_capacidad() {
        let (mut app, tx) = test_app();
        joined(&mut app, &tx, "aabbccdd00112233", "viejo", false);
        for c in "/dm viejo".chars() {
            app.input.insert(c);
        }
        app.send();
        assert_eq!(app.active_dm, None);
        assert!(app.lines().iter().any(|l| l.kind == LineKind::Error && l.text.contains("sin privados cifrados")));
    }

    #[test]
    fn enter_en_pares_abre_privado() {
        let (mut app, tx) = test_app();
        joined(&mut app, &tx, "aabbccdd00112233", "luna", true);
        tx.send(MeshEvent::DirectLink {
            id: "aabbccdd00112233".into(),
            direct: true,
        })
        .unwrap();
        app.drain_mesh();
        app.panel = Panel::Pares;
        app.peer_sel = 0;
        app.on_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        assert_eq!(app.active_dm.as_deref(), Some("aabbccdd00112233"));
        assert_eq!(app.panel, Panel::Chat);
        assert!(app.channel_title().contains("Privado con luna"));
    }

    #[test]
    fn fallo_de_entrega_avisa_en_el_hilo() {
        let (mut app, tx) = test_app();
        joined(&mut app, &tx, "aabbccdd00112233", "luna", true);
        tx.send(MeshEvent::PrivateFailed {
            id: "aabbccdd00112233".into(),
        })
        .unwrap();
        app.drain_mesh();
        assert!(app.active_dm.is_none());
        assert!(app
            .messages
            .get(GENERAL)
            .unwrap()
            .iter()
            .all(|l| !l.text.contains("no se pudo entregar")));
        for c in "/dm luna".chars() {
            app.input.insert(c);
        }
        app.send();
        // El error de entrega ya estaba en dm:aabb… y ahora se ve.
        assert!(app
            .lines()
            .iter()
            .any(|l| l.kind == LineKind::Error && l.text.contains("no se pudo entregar")));
    }
}
