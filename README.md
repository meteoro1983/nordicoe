> Por ahora no hay versiones para descargar: este repositorio está para mostrar el proyecto.

# NORDICOe — ficha técnica

**Instrumento eléctrico de escenario en capas: órgano, piano y sample/sinte.** Plugin CLAP y VST3 para Windows, escrito en Rust.
Creado por Matías (Meteoro) · 2026 · versión 0.1.0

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
