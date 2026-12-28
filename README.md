> Por ahora no hay versiones para descargar: este repositorio está para mostrar el proyecto.

# NORDICOe — ficha técnica

**Instrumento eléctrico de escenario en capas: órgano, piano y sample/sinte.** Plugin CLAP y VST3 para Windows, escrito en Rust.
Creado por Gustavo Silva (Meteoro) · 2026 · versión 1.0.0

## Qué propone

NORDICOe no es un reproductor de muestras con una foto encima. Es un instrumento pensado desde el gesto del tecladista:
un panel donde cada función tiene su lugar físico, tres secciones que suenan juntas y un motor propio que genera el sonido
en tiempo real. Las bibliotecas SoundFont (SF2) conviven con la síntesis para lo que la síntesis todavía no resuelve,
y cada una se muestra a nombre de su autor.

Lo que lo distingue es el detalle con el que se lo ideó:

- **El órgano no está grabado, está construido.** 91 ruedas fónicas con la afinación real de los engranajes del Hammond
  (no es temperamento igual exacto), *foldback*, nueve contactos por tecla que cierran uno tras otro, rebote de contactos,
  *click* de ataque y de suelta, fuga y diafonía entre ruedas, pérdida de nivel al sumar teclas y percusión de disparo
  único con la recarga de su capacitor.
- **El vibrato/chorus es el circuito.** La escalera LC de 18 secciones y el escáner giratorio, a partir de Werner, Dunkel y
  Germain (DAFx-16), con el retardo y la mezcla calibrados.
- **Valores medidos, no puestos a ojo.** Percusión, vibrato, chorus, *click*, distorsión limpia y las velocidades e inercia
  del Leslie se compararon con grabaciones de dos emulaciones de referencia (GSi VB3-II y AIR DB-33). Las grabaciones sirven
  solo para medir: no forman parte del plugin. Quedan sin comparar el timbre del Leslie y la saturación al máximo.
- **Un Leslie con dos rotores.** Bocina y tambor con velocidad e inercia propias, freno con posición de parada, Doppler,
  micrófonos con apertura ajustable y, opcional, un gabinete por respuestas al impulso según el ángulo de la bocina.
- **Pianos y eléctricos por síntesis.** Piano acústico modal con parciales inarmónicos, afinación estirada y cuerdas por
  simpatía; eléctricos tipo *tine* y lengüeta.
- **Sample Synth completo.** Sinte con filtro multimodo y tres envolventes, LFO, unísono, *glide* y arpegiador, máquina de
  cuerdas, o un SF2 con capas A/B/C y editor de sonido desde la pantalla.
- **Efectos como en un instrumento de escenario.** Doce modulaciones en dos columnas, DRIVE válvula/MOSFET, delay, reverb,
  resorte (modelado o por convolución), ecualizador y compresor, con antialiasing en las saturaciones.
- **Pensado para grabar y para tocar en vivo.** El split es opcional (MENU → SPLIT): apagado, los interruptores son ON/OFF
  para todo el teclado; encendido, cada sección va a la zona LO o UP.
- **Se adapta a la ventana del DAW.** Vistas Completo, Rack y Mini (con cada módulo desplegable al 100 %), tamaño libre.
- **Guardado explicado en pantalla.** Bancos USER por sección y presets completos; mantener STORE abre los bancos y la
  pantalla dice qué guarda cada uno.
- **MIDI learn** que sigue funcionando con la ventana cerrada.
- **Respeto por los autores.** El plugin reconoce, clasifica y acredita cada biblioteca, y separa dominio público, atribución
  y uso personal.

## Ficha

| | |
|---|---|
| Formato | CLAP y VST3 (64 bits), Windows |
| Lenguaje | Rust · nih-plug · egui |
| Secciones | Órgano, Piano, Sample/Sinte, en capas, con split opcional |
| Teclado en pantalla | 73 teclas |
| Bibliotecas | SoundFont 2 (las aporta el usuario o vienen en el pack aparte) |
| Licencia del código | MIT (el binario VST3 se distribuye bajo GPLv3 por el enlace que usa) |

NORDICOe no está afiliado ni respaldado por Clavia/Nord, Hammond, Leslie, GSi ni AIR. Las marcas se nombran solo para
describir referencias y compatibilidad, y pertenecen a sus dueños.

## Licencias de lo que usamos

El detalle completo, crate por crate y con sus textos, está en `LICENCIAS_TERCEROS.md` y en la carpeta `LICENCIAS/`.

| Componente | Licencia |
|---|---|
| nih-plug (marco del plugin) | ISC |
| CLAP (formato) / clap-sys | MIT · MIT/Apache-2.0 |
| egui, epaint, baseview | MIT/Apache-2.0 |
| Tipografías incluidas en egui | OFL-1.1 y Ubuntu Font Licence 1.0 |
| Resto de dependencias Rust | MIT, Apache-2.0, ISC, Zlib, BSL-1.0 y compatibles |
| vst3-sys (solo en el binario VST3) | GPL-3.0 |
| IR del gabinete rotatorio «Rotary L 984» (IR-Library, itsmusician) | MIT |
| Escáner de vibrato: Werner, Dunkel, Germain, DAFx-16 | artículo académico citado |
| Tipografías del panel: Barlow Condensed, Titillium Web, Michroma, Share Tech Mono, DIN 1451 (Peter Wiegel) y las del selector de pantalla | SIL OFL 1.1 |

### Pack de bibliotecas (aparte del código)

| Biblioteca | Autor | Licencia |
|---|---|---|
| Steinway B acotado (VCSL) | Versilian Studios | CC0 |
| VSCO 2 CE: violines, violas, chelos, contrabajo, violín solo | Versilian Studios (Sam Gossner, Simon Dalzell) | CC0 |
| Wurlitzer EP200 | Greg Sullivan (mapeo SFZ: kinwie) | CC BY 3.0 |

Las bibliotecas no son parte de NORDICOe: se muestran a nombre de su autor.

## Compilar

    cargo build --release

Copiar `target/release/nordicoe.dll` como `NORDICOe.clap` en la carpeta CLAP del sistema.

VST3 (binario bajo GPLv3):

    cargo build --release --features vst3 --target-dir target/vst3

Copiar `target/vst3/release/nordicoe.dll` como `NORDICOe.vst3/Contents/x86_64-win/NORDICOe.vst3` en la carpeta VST3.

## Licencias: todo lo MIT y GPL del proyecto

El código propio de NORDICOe es MIT (ver LICENSE).

### GPL

Solo al compilar el VST3, que por eso queda bajo GPLv3. El CLAP no incluye nada GPL.

- vst3-sys 0.1.0 — GPLv3

### MIT

- IR-Library «Rotary L 984» (respuestas al impulso del Leslie) — MIT — Conner / itsmusician
- adler2 2.0.1 — 0BSD OR MIT OR Apache-2.0 — Jonas Schievink, oyvindln
- ahash 0.8.12 — MIT OR Apache-2.0 — Tom Kaitchuck
- anyhow 1.0.104 — MIT OR Apache-2.0 — David Tolnay
- anymap3 1.1.0 — BlueOak-1.0.0 OR MIT OR Apache-2.0 — Olivier 'reivilibre' (fork maintainer), Chris Morgan (original author)
- atomic_float 0.1.0 — Apache-2.0 OR MIT OR Zlib — Thom Chiovoloni
- atomic_refcell 0.1.14 — Apache-2.0 OR MIT — Bobby Holley
- atty 0.2.14 — MIT — softprops
- autocfg 1.5.1 — Apache-2.0 OR MIT — Josh Stone
- backtrace 0.3.77 — MIT OR Apache-2.0 — The Rust Project Developers
- baseview 0.1.0 — MIT OR Apache-2.0 — William Light, Charles Saracco, Mirko Covizzi
- bitflags 1.3.2 — MIT/Apache-2.0 — The Rust Project Developers
- bitflags 2.13.2 — MIT OR Apache-2.0 — The Rust Project Developers
- bytemuck 1.25.2 — Zlib OR Apache-2.0 OR MIT — Lokathor
- bytemuck_derive 1.12.1 — Zlib OR Apache-2.0 OR MIT — Lokathor
- cfg-if 1.0.5 — MIT OR Apache-2.0 — Alex Crichton
- cfg_aliases 0.2.2 — MIT — Zicklag
- clap-sys 0.5.0 — MIT/Apache-2.0 — Micah Johnston, Robbert van der Helm
- copypasta 0.10.2 — MIT / Apache-2.0 — Christian Duerr
- crc32fast 1.5.3 — MIT OR Apache-2.0 — Sam Rijs, Alex Crichton
- crossbeam 0.8.5 — MIT OR Apache-2.0
- crossbeam-channel 0.5.17 — MIT OR Apache-2.0
- crossbeam-deque 0.8.8 — MIT OR Apache-2.0
- crossbeam-epoch 0.9.21 — MIT OR Apache-2.0
- crossbeam-queue 0.3.14 — MIT OR Apache-2.0
- crossbeam-utils 0.8.23 — MIT OR Apache-2.0
- cursor-icon 1.2.0 — MIT OR Apache-2.0 OR Zlib — Kirill Chibisov
- deranged 0.5.9 — MIT OR Apache-2.0 — Jacob Pratt
- dpi 0.1.2 — Apache-2.0 AND MIT
- ecolor 0.31.1 — MIT OR Apache-2.0 — Emil Ernerfeldt, Andreas Reich
- egui 0.31.1 — MIT OR Apache-2.0 — Emil Ernerfeldt
- egui-baseview 0.5.0 — MIT — Billy Messenger
- egui_glow 0.31.1 — MIT OR Apache-2.0 — Emil Ernerfeldt
- emath 0.31.1 — MIT OR Apache-2.0 — Emil Ernerfeldt
- epaint 0.31.1 — MIT OR Apache-2.0 — Emil Ernerfeldt
- epaint_default_fonts 0.31.1 — (MIT OR Apache-2.0) AND OFL-1.1 AND Ubuntu-font-1.0 — Emil Ernerfeldt
- fdeflate 0.3.7 — MIT OR Apache-2.0 — The image-rs Developers
- flate2 1.1.10 — MIT OR Apache-2.0 — Alex Crichton, Josh Triplett
- getrandom 0.2.17 — MIT OR Apache-2.0 — The Rand Project Developers
- glow 0.16.0 — MIT OR Apache-2.0 OR Zlib — Joshua Groves, Dzmitry Malyshau
- itoa 1.0.18 — MIT OR Apache-2.0 — David Tolnay
- keyboard-types 0.6.2 — MIT/Apache-2.0 — Pyfisch
- lock_api 0.4.14 — MIT OR Apache-2.0 — Amanieu d'Antras
- log 0.4.35 — MIT OR Apache-2.0 — The Rust Project Developers
- memchr 2.8.3 — Unlicense OR MIT — Andrew Gallant, bluss
- memoffset 0.9.1 — MIT — Gilad Naaman
- midi-consts 0.1.0 — MIT OR Apache-2.0 — Pieter Penninckx
- miniz_oxide 0.8.9 — MIT OR Zlib OR Apache-2.0 — Frommi, oyvindln, Rich Geldreich richgel99@gmail.com
- miniz_oxide 0.9.1 — MIT OR Zlib OR Apache-2.0 — Frommi, oyvindln, Rich Geldreich richgel99@gmail.com
- nohash-hasher 0.2.0 — Apache-2.0 OR MIT — Parity Technologies
- num-conv 0.2.2 — MIT OR Apache-2.0 — Jacob Pratt
- once_cell 1.21.4 — MIT OR Apache-2.0 — Aleksey Kladov
- open 5.4.5 — MIT — Sebastian Thiel
- parking_lot 0.12.5 — MIT OR Apache-2.0 — Amanieu d'Antras
- parking_lot_core 0.9.12 — MIT OR Apache-2.0 — Amanieu d'Antras
- pin-project-lite 0.2.17 — Apache-2.0 OR MIT
- png 0.18.1 — MIT OR Apache-2.0 — The image-rs Developers
- powerfmt 0.2.1 — MIT OR Apache-2.0 — Jacob Pratt
- proc-macro2 1.0.107 — MIT OR Apache-2.0 — David Tolnay, Alex Crichton
- profiling 1.0.18 — MIT OR Apache-2.0 — Philip Degarmo
- quote 1.0.47 — MIT OR Apache-2.0 — David Tolnay
- raw-window-handle 0.5.2 — MIT OR Apache-2.0 OR Zlib — Osspial
- raw-window-handle 0.6.2 — MIT OR Apache-2.0 OR Zlib — Osspial
- rustc-demangle 0.1.28 — MIT/Apache-2.0 — Alex Crichton
- scopeguard 1.2.0 — MIT OR Apache-2.0 — bluss
- serde 1.0.229 — MIT OR Apache-2.0 — Erick Tryzelaar, David Tolnay
- serde_core 1.0.229 — MIT OR Apache-2.0 — Erick Tryzelaar, David Tolnay
- serde_derive 1.0.229 — MIT OR Apache-2.0 — Erick Tryzelaar, David Tolnay
- serde_json 1.0.154 — MIT OR Apache-2.0
- simd-adler32 0.3.10 — MIT — Marvin Countryman
- smallvec 1.16.4 — MIT OR Apache-2.0 — The Servo Project Developers
- smol_str 0.2.2 — MIT OR Apache-2.0 — Aleksey Kladov
- syn 1.0.109 — MIT OR Apache-2.0 — David Tolnay
- syn 3.0.9 — MIT OR Apache-2.0 — David Tolnay
- termcolor 1.4.1 — Unlicense OR MIT — Andrew Gallant
- thiserror 2.0.21 — MIT OR Apache-2.0 — David Tolnay
- thiserror-impl 2.0.21 — MIT OR Apache-2.0 — David Tolnay
- time 0.3.55 — MIT OR Apache-2.0 — Jacob Pratt, Time contributors
- time-core 0.1.9 — MIT OR Apache-2.0 — Jacob Pratt, Time contributors
- time-macros 0.2.32 — MIT OR Apache-2.0 — Jacob Pratt, Time contributors
- tracing 0.1.44 — MIT — Eliza Weisman, Tokio Contributors
- tracing-core 0.1.36 — MIT — Tokio Contributors
- ttf-parser 0.25.1 — MIT OR Apache-2.0 — Caleb Maclennan, Laurenz Stampfl, Yevhenii Reizner
- unicode-ident 1.0.27 — (MIT OR Apache-2.0) AND Unicode-3.0 — David Tolnay
- unicode-segmentation 1.13.3 — MIT OR Apache-2.0 — kwantam, Manish Goregaokar
- uuid 0.8.2 — Apache-2.0 OR MIT — Ashley Mannix<ashleymannix@live.com.au>, Christopher Armstrong, Dylan DPC<dylan.dpc@gmail.com>
- version_check 0.9.5 — MIT/Apache-2.0 — Sergio Benitez
- vst3-com 0.1.0 — MIT — Microsoft Corp., Mike Hilgendorf
- vst3-com-macros 0.2.0 — MIT — Microsoft Corp.
- vst3-com-macros-support 0.2.0 — MIT — Microsoft Corp.
- widestring 1.2.1 — MIT OR Apache-2.0
- winapi 0.3.9 — MIT/Apache-2.0 — Peter Atashian
- winapi-util 0.1.11 — Unlicense OR MIT — Andrew Gallant
- windows 0.44.0 — MIT OR Apache-2.0 — Microsoft
- windows-link 0.2.1 — MIT OR Apache-2.0
- windows-sys 0.52.0 — MIT OR Apache-2.0 — Microsoft
- windows-sys 0.61.2 — MIT OR Apache-2.0
- windows-targets 0.42.2 — MIT OR Apache-2.0 — Microsoft
- windows-targets 0.52.6 — MIT OR Apache-2.0 — Microsoft
- windows_x86_64_msvc 0.42.2 — MIT OR Apache-2.0 — Microsoft
- windows_x86_64_msvc 0.52.6 — MIT OR Apache-2.0 — Microsoft
- zerocopy 0.8.63 — BSD-2-Clause OR Apache-2.0 OR MIT
- zmij 1.0.23 — MIT — David Tolnay

En las dependencias con varias licencias (MIT o Apache) se puede elegir cualquiera. Los textos completos están en LICENCIAS/ y la tabla de todas las dependencias, en LICENCIAS_TERCEROS.md. Las tipografías son SIL OFL 1.1.
