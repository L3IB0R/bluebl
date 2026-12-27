# BlueBl

**Habla sin internet.** BlueBl es una aplicación de terminal para conversar por
Bluetooth con quien esté cerca: sin WiFi, sin datos móviles y sin servidores.
Si hay una persona a unos metros, ya podéis hablar — y si hay más entre medias,
los mensajes saltan solos de uno a otro hasta llegar.

Va ligera y cabe en pantallas pequeñas, trae 42 temas, se empareja con la app
móvil mediante un QR y todo lo que se envía va firmado por quien lo escribe.

```
 ┌ Pares ────────────┐ ┌ #general ───────────────────────────────┐
 │ ★ akaomi 5ff83ae9 │ │ [04:12] akaomi: ¿me ves?                │
 │ ● 6a3f   ♥ 2c81   │ │ [04:12] kaomi: sí, malla viva           │
 │                   │ │                                          │
 └───────────────────┘ └──────────────────────────────────────────┘
 BlueBl · #general  ⌁ mesh ble · cómodo · Dracula · Chat
```

Página web: **https://bluebl.surge.sh**

## Características

- **Cero internet.** Sólo radio Bluetooth LE: anuncio, escaneo y mensajes
  saltando en malla (TTL + deduplicación, retransmisión entre vecinos).
- **Malla real.** Cada nodo reenvía los paquetes que no son suyos mientras
  le quede TTL, así dos personas sin línea directa se hablan a través de un
  tercero.
- **Mensajes firmados.** Identidad Ed25519 + X25519 por equipo; el peer ID
  se deriva de la clave pública y un anuncio que no cuadra se descarta.
- **Compatibilidad de protocolo.** Cabecera, flags, padding determinista,
  compresión raw-deflate, TLV de anuncio y fragmentación de paquetes grandes
  con el mismo formato por el aire que la app de referencia (hay tests que
  comparan byte a byte con vectores fijos).
- **Un solo canal: `#general`.** El chat público viaja como texto UTF-8
  plano, igual que lo hace la app: lo que escribes en BlueBl se ve en su
  pantalla y lo que escribe ella se ve aquí, sin ruido ni mensajes
  cruzados de canales ajenos.
- **Menciones `@apodo`.** Si escribes `@` y el apodo de alguien de la malla,
  el mensaje viaja como `ChatMessage` binario con `mentions` (compatible con
  la app Android) y, cuando te mencionan, la línea se resalta en color de acento y negrita (sin etiqueta extra: el @apodo del mensaje lo explica).
- **Privados cifrados (solo alcance directo).** Con `/dm APODO` — o `intro`
  sobre un par en el panel Pares — se abre un hilo privado por persona.
  Cada mensaje viaja cifrado con X25519 (claves Noise de identidad) + HKDF +
  ChaCha20-Poly1305, firmado con Ed25519 y dirigido al peer ID del
  destinatario; solo se envía por el enlace BLE directo con esa persona, sin
  relevo ni difusión, y el historial queda separado de `#general`. `Esc`
  (con la entrada vacía) o `/general` vuelven al chat público.
- **42 temas** en cuatro categorías (base y accesibilidad, terminales,
  juegos, cine), con selector en caliente (Ctrl+T) y persistencia.
- **Panel adaptable.** Pantalla ancha con la lista de pares a la izquierda;
  en pantallas estrechas (Termux o cualquier consola pequeña) un solo panel
  que cambias con Tab.
  Tres densidades de texto: `compacto`, `comodo`, `grande`.
- **Detección de dependencias** estilo terminal: `--deps` comprueba radio,
  servicio y adaptador, e indica el comando exacto para instalar lo que
  falte en tu distribución (o en Termux).

## Instalación rápida

```sh
git clone https://github.com/L3IB0R/bluebl.git && cd bluebl && sh install.sh
```

O en una línea, sin clonar nada:

```sh
curl -fsSL https://raw.githubusercontent.com/L3IB0R/bluebl/master/install.sh | sh
```

También puedes bajar el código desde las
[releases](https://github.com/L3IB0R/bluebl/releases) y ejecutar
`sh install.sh` dentro de la carpeta.

El instalador comprueba tu sistema, instala lo que falte (Bluetooth,
compilador, cabeceras de D-Bus), **actualiza BlueZ si es anterior a la
5.78** (hace falta para el anuncio LE), compila BlueBl y lo deja en
`~/.local/bin/bluebl`. Opciones:

```sh
sh install.sh -y         # sin preguntas
sh install.sh --no-deps  # no toca el sistema: sólo compila e instala
```

Sólo pide permiso de administrador para los paquetes del sistema; todo lo
demás ocurre en tu usuario.

## Requisitos

- **Linux** con BlueZ **5.78 o más** (casi todo lo trae ya; el instalador
  comprueba la versión y lo actualiza si está viejo — en Ubuntu 24.04 /
  Mint 22.x el repo oficial se queda en 5.72 y hace falta el PPA
  `ppa:giner/bluez`, que el propio instalador añade).
  - Debian/Ubuntu: `sudo apt install bluez libdbus-1-dev`
  - Fedora: `sudo dnf install bluez dbus-devel`
  - Arch: `sudo pacman -S bluez bluez-utils dbus`
  - Termux: `pkg install bluez`
- Un adaptador Bluetooth LE (cualquier portátil de los últimos años).
- Rust (sólo para compilar desde el código).

Comprueba tu equipo con:

```sh
bluebl --deps
```

## Solución de problemas

**`RegisterAdvertisement ... Invalid Parameters (0x0d)` o «sin radio»
con BlueZ instalado.** Es el bug de publicidad extendida de BlueZ
anterior a la 5.78: el daemon rechaza el anuncio LE y BlueBl no puede
escuchar ni hablar. Solución, en orden:

1. Mira qué versión tienes: `bluebl --deps` (o `bluetoothd -v`).
2. Si es anterior a 5.78, actualiza:
   - Ubuntu 24.04 / Mint 22.x / bases *noble* (el repo oficial sólo
     llega a 5.72):

     ```sh
     sudo add-apt-repository ppa:giner/bluez
     sudo apt update && sudo apt install bluez
     ```

   - El resto de distros, con tu gestor habitual
     (`sudo apt install --only-upgrade bluez`, `sudo dnf upgrade bluez`,
     `sudo pacman -Syu bluez`…). Busca el paquete en tu distro:
     <https://pkgs.org/search/?q=bluez>
3. Reinicia el servicio: `sudo systemctl restart bluetooth`.
4. Vuelve a comprobar: `bluebl --deps` debe marcar
   `✓ BlueZ (bluetoothd): 5.78` o superior.

`sh install.sh` hace todos estos pasos por ti (con tu permiso) cuando
detecta BlueZ viejo.

**La radio aparece bloqueada.** Desbloquéala:

```sh
sudo rfkill unblock bluetooth
```

**El servicio no arranca.** Actívalo:

```sh
sudo systemctl enable --now bluetooth
```

## Compilar e instalar

```sh
cargo build --release
cargo install --path .        # deja el binario en ~/.cargo/bin
```

## Uso

```sh
bluebl                    # arranca con la configuración guardada
bluebl -t dracula         # arranca con un tema y lo guarda
bluebl --themes           # lista los 42 temas por categoría
bluebl --deps             # estado de la radio y cómo instalarla
bluebl --nodo             # modo nodo en segundo plano (sin interfaz)
bluebl --nodo --off       # detener el modo nodo
```

Dentro del programa:

| Tecla | Acción |
|---|---|
| `intro` | enviar mensaje (en Pares: abrir privado con el par seleccionado) |
| `esc` | limpiar entrada; vacía: volver a `#general` |
| `tab` | cambiar de panel |
| `↑ ↓` / `avpag` `rePag` | desplazar el chat |
| `f1` o `ctrl+H` | ayuda (`/help`) |
| `ctrl+W` | quién está en la malla (`/who`) |
| `ctrl+F` | tu huella digital (`/fp`) |
| `ctrl+P` | QR de emparejamiento (`/pair`) |
| `ctrl+N` | tu apodo (`/nick`) |
| `ctrl+L` | limpiar el chat (`/clear`) |
| `ctrl+T` | selector de temas |
| `f6` | modo nodo (repetidor) — con confirmación |
| `ctrl+Q` | salir (apaga la radio y guarda la config) |

Comandos de chat:

```
/nick NOMBRE     cambiar apodo          /who            quién está en la malla
/me ACCIÓN       acción en tercera      /peers          lista de pares
/theme NOMBRE    cambiar tema           /density N      compacto | comodo | grande
/pair            QR + huella            /fp [apodo]     huella para comparar
/accept APODO    contacto verificado    /deps           radio del sistema
/clear           vaciar el chat         /nodo           modo nodo (repetidor)
/dm APODO        privado cifrado        /general        volver a #general
/help            esta ayuda
```

## Modo nodo (repetidor)

El modo nodo deja un equipo funcionando como repetidor de la malla: no
escribe, sólo reenvía los paquetes que recibe hacia sus vecinos, con lo
que la red llega más lejos. Tres formas de activarlo:

- **`f6`** dentro del programa (pide confirmación; `f6` otra vez sale).
- **`/nodo`** — lo mismo, desde la barra de comandos.
- **`bluebl --nodo`** — en segundo plano, sin interfaz. El log queda en
  `~/.config/bluebl/nodo.log` y se detiene con `bluebl --nodo --off`.

Con honestidad: el modo nodo sólo reenvía el **chat público en
difusión** que ya circula por la malla. Los privados cifrados nunca pasan
por un nodo repetidor: van dirigidos y solo se entregan por enlace directo
entre las dos personas, así que un nodo no puede leerlos ni reenviarlos.

## Configuración

`~/.config/bluebl/config`, formato `clave=valor`:

```
nick=akaomi
theme=pip-boy-verde
density=comodo
```

## Agradecimientos

- **[bitchat](https://github.com/permissionlesstech/bitchat)** — la aplicación
  móvil que inspira este proyecto. De ahí viene la idea de hablar sin internet
  ni servidores, la manera de emparejar equipos con un QR y buena parte del
  protocolo por el aire: BlueBl nace como su complemento en la terminal, y la
  compatibilidad con ella se logró leyendo y estudiando su código con
  detalle. Sin esa app abierta, esto no existiría.
- A quienes prueban, avisan y aguantan los errores con buen humor.

## Licencia

MIT
