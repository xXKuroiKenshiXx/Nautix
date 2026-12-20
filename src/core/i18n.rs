//! Translations. English strings are the keys; other languages map them.
//! Missing translations fall back to English, so the UI never shows a blank.
//! To add a language: add a `Lang` variant and a table like `es()`.

use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Lang {
    Auto,
    En,
    Es,
}

const EN: u8 = 0;
const ES: u8 = 1;
static ACTIVE: AtomicU8 = AtomicU8::new(EN);

pub fn set(lang: Lang) {
    let code = match lang {
        Lang::En => EN,
        Lang::Es => ES,
        Lang::Auto => {
            if system_language().starts_with("es") {
                ES
            } else {
                EN
            }
        }
    };
    ACTIVE.store(code, Ordering::Relaxed);
}

/// Translates an English UI string.
pub fn tr(s: &'static str) -> &'static str {
    match ACTIVE.load(Ordering::Relaxed) {
        ES => es(s).unwrap_or(s),
        _ => s,
    }
}

/// Translates and fills `{name}` placeholders.
pub fn trf(s: &'static str, args: &[(&str, String)]) -> String {
    let mut out = tr(s).to_string();
    for (k, v) in args {
        out = out.replace(&format!("{{{k}}}"), v);
    }
    out
}

#[cfg(windows)]
fn system_language() -> String {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetUserDefaultLocaleName(buf: *mut u16, len: i32) -> i32;
    }
    let mut buf = [0u16; 85];
    // SAFETY: buffer length matches the array (LOCALE_NAME_MAX_LENGTH = 85).
    let n = unsafe { GetUserDefaultLocaleName(buf.as_mut_ptr(), buf.len() as i32) };
    if n <= 1 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..(n - 1) as usize]).to_lowercase()
}

#[cfg(not(windows))]
fn system_language() -> String {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty()))
        .unwrap_or_default()
        .to_lowercase()
}

fn es(s: &str) -> Option<&'static str> {
    Some(match s {
        // Places
        "Home" => "Inicio",
        "Desktop" => "Escritorio",
        "Documents" => "Documentos",
        "Downloads" => "Descargas",
        "Music" => "Música",
        "Pictures" => "Imágenes",
        "Movies" => "Videos",
        "Favorites" => "Favoritos",
        "Locations" => "Ubicaciones",
        "This PC" => "Este equipo",
        "Computer" => "Equipo",
        "Folders" => "Carpetas",
        "Devices and drives" => "Dispositivos y unidades",
        "Local Disk" => "Disco local",
        "USB Drive" => "Unidad USB",
        "Network Drive" => "Unidad de red",
        "CD Drive" => "Unidad de CD",
        "{free} free of {total}" => "{free} libres de {total}",
        "Reading…" => "Leyendo…",
        "No media" => "Sin medio",
        // Toolbar and menus
        "Back" => "Atrás",
        "Forward" => "Adelante",
        "Search" => "Buscar",
        "as Icons" => "como íconos",
        "as List" => "como lista",
        "as Thumbnails" => "como miniaturas",
        "New Window" => "Nueva ventana",
        "New Folder" => "Nueva carpeta",
        "Open in Terminal" => "Abrir en terminal",
        "Run" => "Ejecutar",
        "Run in Terminal" => "Ejecutar en terminal",
        "Compress" => "Comprimir",
        "Extract Here" => "Extraer aquí",
        "Make Link" => "Crear enlace",
        "Open With…" => "Abrir con…",
        "Open With" => "Abrir con",
        "No apps found" => "No se encontraron apps",
        "Set as Default" => "Establecer como predeterminada",
        "Scripts" => "Scripts",
        "Open Scripts Folder" => "Abrir carpeta de scripts",
        "Compressing…" => "Comprimiendo…",
        "Extracting…" => "Extrayendo…",
        "Created “{name}”" => "Se creó “{name}”",
        "Could not compress" => "No se pudo comprimir",
        "Could not extract" => "No se pudo extraer",
        "Extracted to “{dest}”" => "Extraído en “{dest}”",
        "Could not create link" => "No se pudo crear el enlace",
        "{n} link(s) created" => "{n} enlace(s) creado(s)",
        "“{app}” is now the default for {mime}" => "“{app}” es ahora la app predeterminada para {mime}",
        "Could not change the default app" => "No se pudo cambiar la app predeterminada",
        "Archive" => "Archivo",
        "(link)" => "(enlace)",
        "No program to extract this archive was found" => "No se encontró un programa para extraer este archivo",
        "Turn on Developer Mode in Windows to create links" => "Activa el Modo de desarrollador de Windows para crear enlaces",
        "Link in" => "Enlazar en",
        "Extract to" => "Extraer en",
        "Use system title bar" => "Usar la barra de título del sistema",
        "The desktop's own window frame (GNOME, KDE…)" => "El marco de ventana del escritorio (GNOME, KDE…)",
        "Show Hidden Files" => "Mostrar archivos ocultos",
        "Show Path Bar" => "Mostrar barra de ruta",
        "Show Path Bar (bottom)" => "Mostrar barra de ruta inferior",
        "Show Address Bar (top)" => "Mostrar barra de direcciones superior",
        "Clickable path at the top; off shows just the folder name" => "Ruta clicable arriba; apagada muestra solo el nombre de la carpeta",
        "Show Status Bar" => "Mostrar barra de estado",
        "Settings…" => "Configuración…",
        "About Nautix" => "Acerca de Nautix",
        "Paste Item" => "Pegar",
        "View as" => "Ver como",
        "Sort By" => "Ordenar por",
        "Icons" => "Íconos",
        "List" => "Lista",
        "Thumbnails" => "Miniaturas",
        "Name" => "Nombre",
        "Kind" => "Tipo",
        "Date Modified" => "Fecha de modificación",
        "Date" => "Fecha",
        "Size" => "Tamaño",
        "Copy Location" => "Copiar ubicación",
        "Open" => "Abrir",
        "Move to Trash" => "Mover a la papelera",
        "Rename" => "Renombrar",
        "Cut" => "Cortar",
        "Copy" => "Copiar",
        "Copy as Pathname" => "Copiar como ruta",
        "Size (Ctrl + mouse wheel)" => "Tamaño (Ctrl + rueda del mouse)",
        // Status and messages
        "This folder is empty" => "Esta carpeta está vacía",
        "No Results" => "Sin resultados",
        "{n} item(s)" => "{n} elemento(s)",
        "{n} drive(s)" => "{n} unidad(es)",
        "{s} of {n} selected" => "{s} de {n} seleccionados",
        "{size} available" => "{size} disponibles",
        "{n} item(s) cut" => "{n} elemento(s) cortado(s)",
        "{n} item(s) copied" => "{n} elemento(s) copiado(s)",
        "{n} item(s) moved to Trash" => "{n} elemento(s) movido(s) a la papelera",
        "{n} item(s) could not be pasted" => "{n} elemento(s) no se pudieron pegar",
        "Cannot open" => "No se puede abrir",
        "Could not move to Trash" => "No se pudo mover a la papelera",
        "Could not open a terminal" => "No se pudo abrir una terminal",
        "is not a folder" => "no es una carpeta",
        "An item with that name already exists" => "Ya existe un elemento con ese nombre",
        // Dialogs
        "untitled folder" => "carpeta sin título",
        "Create" => "Crear",
        "Cancel" => "Cancelar",
        "Version" => "Versión",
        "Open “{name}”?" => "¿Abrir «{name}»?",
        "This file is a program or script. Only open it if you trust where it came from." => {
            "Este archivo es un programa o script. Ábrelo solo si confías en su origen."
        }
        "A fast, lightweight Finder-style file manager for Windows and Linux." => {
            "Un gestor de archivos rápido y liviano, estilo Finder, para Windows y Linux."
        }
        "Name cannot be empty" => "El nombre no puede estar vacío",
        "“.” and “..” are reserved names" => "«.» y «..» son nombres reservados",
        "Names cannot contain \\ / : * ? \" < > |" => "Los nombres no pueden contener \\ / : * ? \" < > |",
        "Names cannot contain “/”" => "Los nombres no pueden contener «/»",
        "This name is reserved by Windows" => "Windows reserva este nombre",
        // Settings
        "General" => "General",
        "Appearance" => "Apariencia",
        "Views" => "Vistas",
        "Performance" => "Rendimiento",
        "Privacy & Security" => "Privacidad y seguridad",
        "About" => "Acerca de",
        "Opening" => "Apertura",
        "Open folders and files with" => "Abrir carpetas y archivos con",
        "Double click" => "Doble clic",
        "Single click" => "Un clic",
        "New windows open" => "Las ventanas nuevas abren",
        "Last folder" => "Última carpeta",
        "Language" => "Idioma",
        "Automatic follows your system language" => "Automático usa el idioma del sistema",
        "Automatic" => "Automático",
        "Files" => "Archivos",
        "Show hidden files" => "Mostrar archivos ocultos",
        "Show all filename extensions" => "Mostrar todas las extensiones",
        "Programs always show their extension" => "Los programas siempre muestran su extensión",
        "Show drives in the sidebar" => "Mostrar unidades en la barra lateral",
        "Restore Defaults" => "Restaurar valores",
        "Light" => "Claro",
        "Dark" => "Oscuro",
        "Accent color" => "Color de acento",
        "Window" => "Ventana",
        "Corner radius" => "Radio de esquinas",
        "Interface scale" => "Escala de la interfaz",
        "Sidebar width" => "Ancho de la barra lateral",
        "Bars" => "Barras",
        "Default view" => "Vista predeterminada",
        "Sizes" => "Tamaños",
        "Icon size" => "Tamaño de íconos",
        "Thumbnail size" => "Tamaño de miniaturas",
        "List row height" => "Alto de filas de la lista",
        "Tip: hold Ctrl and turn the mouse wheel to resize items in any view." => {
            "Consejo: mantén Ctrl y gira la rueda del mouse para cambiar el tamaño en cualquier vista."
        }
        "Previews and order" => "Vistas previas y orden",
        "Show image previews" => "Mostrar vistas previas de imágenes",
        "Sort by" => "Ordenar por",
        "Descending order" => "Orden descendente",
        "Keep folders on top" => "Carpetas primero",
        "Rendering" => "Renderizado",
        "Graphics backend" => "Motor gráfico",
        "OpenGL starts faster and uses less memory" => "OpenGL abre más rápido y usa menos memoria",
        "Vertical sync" => "Sincronización vertical",
        "Prevents tearing; takes effect after restart" => "Evita cortes de imagen; se aplica al reiniciar",
        "Restart Nautix to use the new graphics backend." => "Reinicia Nautix para usar el nuevo motor gráfico.",
        "Memory" => "Memoria",
        "Open new windows in the same process" => "Abrir ventanas nuevas en el mismo proceso",
        "Each extra window costs a few MB instead of a whole app" => "Cada ventana extra cuesta unos pocos MB en vez de una app entera",
        "Previews are cached (max. 300) and freed automatically" => "Las vistas previas se guardan (máx. 300) y se liberan solas",
        "Ask before opening programs" => "Preguntar antes de abrir programas",
        "Confirm before running .exe, .bat, .ps1, .msi, shortcuts…" => {
            "Confirmar antes de ejecutar .exe, .bat, .ps1, .msi, accesos directos…"
        }
        "How Nautix protects you" => "Cómo te protege Nautix",
        "Nautix never connects to the internet." => "Nautix nunca se conecta a internet.",
        "Image previews use a memory-safe decoder with size limits; a broken file cannot crash the app." => {
            "Las vistas previas usan un decodificador seguro con límites de tamaño; un archivo dañado no puede cerrar la app."
        }
        "File names that hide their real extension (Unicode tricks) are shown with a visible marker." => {
            "Los nombres que ocultan su extensión real (trucos Unicode) se muestran con una marca visible."
        }
        "Copying never follows links outside the folder you selected." => "Al copiar nunca se siguen enlaces fuera de la carpeta elegida.",
        "Deleted items go to the Trash, never straight to permanent deletion." => {
            "Lo que borras va a la papelera, nunca se elimina permanentemente de inmediato."
        }
        "Default file manager" => "Gestor de archivos predeterminado",
        "Use Nautix as the default file manager" => "Usar Nautix como gestor de archivos predeterminado",
        "Folders, drives and Win+E open in Nautix. Turn off to go back to Explorer." => {
            "Carpetas, unidades y Win+E se abren en Nautix. Desactívalo para volver al Explorador."
        }
        "Folders open in Nautix." => "Las carpetas se abren en Nautix.",
        "Icon style" => "Estilo de íconos",
        "System" => "Sistema",
        "System uses the same icons as Windows Explorer" => "Sistema usa los mismos íconos que el Explorador de Windows",
        "System icons are only available on Windows for now" => "Por ahora los íconos del sistema solo están en Windows",
        "Recent folders" => "Carpetas recientes",
        "Address bar history" => "Historial de la barra de direcciones",
        "{n} folder(s), stored only on this computer" => "{n} carpeta(s), guardadas solo en este equipo",
        "Clear" => "Borrar",
        "Properties" => "Propiedades",
        "Quick Look" => "Vista rápida",
        "Could not open Properties" => "No se pudieron abrir las propiedades",
        "Location" => "Ubicación",
        "Created" => "Creado",
        "Modified" => "Modificado",
        "Accessed" => "Último acceso",
        "Attributes" => "Atributos",
        "Read-only" => "Solo lectura",
        "Hidden" => "Oculto",
        "Normal" => "Normal",
        "Calculating…" => "Calculando…",
        "Contains" => "Contiene",
        "{files} file(s), {folders} folder(s)" => "{files} archivo(s), {folders} carpeta(s)",
        "{size} ({bytes} bytes)" => "{size} ({bytes} bytes)",
        "Windows Properties…" => "Propiedades de Windows…",
        "Close" => "Cerrar",
        "Space bar preview" => "Vista previa con la barra espaciadora",
        "Preview with" => "Previsualizar con",
        "Built-in" => "Integrada",
        "QuickLook must be installed; otherwise the built-in preview is used" => {
            "QuickLook debe estar instalado; si no, se usa la vista previa integrada"
        }
        "Press Space to close" => "Pulsa Espacio para cerrar",
        "Selection mode" => "Modo selección",
        "Selection mode: on" => "Modo selección: activado",
        "Move to" => "Mover a",
        "Copy to" => "Copiar a",
        "New Folder with Items" => "Nueva carpeta con los elementos",
        "Move {n} item(s) to Trash" => "Mover {n} elemento(s) a la papelera",
        "Uncheck All" => "Desmarcar todo",
        "{n} checked — right-click or Delete to act on them" => "{n} marcado(s) — clic derecho o Supr para actuar sobre ellos",
        "{n} item(s) could not be moved" => "{n} elemento(s) no se pudieron mover",
        "{n} item(s) moved to “{dest}”" => "{n} elemento(s) movido(s) a «{dest}»",
        "{n} item(s) copied to “{dest}”" => "{n} elemento(s) copiado(s) a «{dest}»",
        "Drop to copy here" => "Suelta para copiar aquí",
        "Window buttons" => "Botones de ventana",
        "Style" => "Estilo",
        "Position" => "Posición",
        "Left" => "Izquierda",
        "Right" => "Derecha",
        "Applied when you release the slider" => "Se aplica al soltar el control",
        "Nothing to undo" => "Nada para deshacer",
        "Nothing to redo" => "Nada para rehacer",
        "Could not undo" => "No se pudo deshacer",
        "Could not redo" => "No se pudo rehacer",
        "Undo: {n} item(s) moved back" => "Deshecho: {n} elemento(s) devuelto(s) a su lugar",
        "Undo: {n} copied item(s) removed" => "Deshecho: {n} copia(s) quitada(s)",
        "Undo: name restored" => "Deshecho: nombre restaurado",
        "Undo: new folder removed" => "Deshecho: carpeta nueva quitada",
        "Undo: {n} item(s) restored from Trash" => "Deshecho: {n} elemento(s) restaurado(s) de la papelera",
        "Undo: done" => "Deshecho",
        "Redo: {n} item(s)" => "Rehecho: {n} elemento(s)",
        "Working…" => "Trabajando…",
        "Also with Ctrl+H" => "También con Ctrl+H",
        "Window size when opening" => "Tamaño de la ventana al abrir",
        "Remember last" => "Recordar el último",
        "Fixed" => "Fijo",
        "Maximized" => "Maximizada",
        "Width × height" => "Ancho × alto",
        "Use current size" => "Usar tamaño actual",
        "Zoom" => "Zoom",
        "Animate Ctrl + mouse wheel" => "Animar Ctrl + rueda del mouse",
        "Off: jumps between sizes instantly, like Explorer" => "Apagado: salta entre tamaños al instante, como el Explorador",
        "Memory use" => "Uso de memoria",
        "More keeps more previews, icons and folders ready: Back/Forward and scrolling feel instant" => {
            "Más memoria deja listas más vistas previas, íconos y carpetas: Atrás/Adelante y el desplazamiento se sienten instantáneos"
        }
        "Low" => "Bajo",
        "High" => "Alto",
        "New Tab" => "Nueva pestaña",
        "Open in New Tab" => "Abrir en una pestaña nueva",
        "Tabs" => "Pestañas",
        "Tab dots position" => "Posición de los puntos de pestañas",
        "Above files" => "Sobre los archivos",
        "Sidebar bottom" => "Abajo en la barra lateral",
        "When not in use" => "Cuando no se usan",
        "They come back on hover or when you switch tabs" => "Vuelven al pasar el mouse o al cambiar de pestaña",
        "Dim" => "Atenuar",
        "Fade out" => "Ocultar suave",
        "Hide instantly" => "Ocultar al instante",
        "Shortcuts" => "Atajos",
        "Press keys…" => "Presiona las teclas…",
        "Click a shortcut and press the new keys. Esc cancels, Backspace restores the default." => {
            "Haz clic en un atajo y presiona las teclas nuevas. Esc cancela, Retroceso restaura el original."
        }
        "Close Tab" => "Cerrar pestaña",
        "Next Tab" => "Pestaña siguiente",
        "Previous Tab" => "Pestaña anterior",
        "Parent Folder" => "Carpeta superior",
        "Reload" => "Recargar",
        "Edit Address" => "Editar dirección",
        "Select All" => "Seleccionar todo",
        "Theme" => "Tema",
        "Layout" => "Diseño",
        "Buttons position" => "Posición de los botones",
        "View" => "Vista",
        "Content" => "Contenido",
        "Order" => "Orden",
        "Choose Folder…" => "Elegir carpeta…",
        "Move to…" => "Mover a…",
        "Move Here" => "Mover aquí",
        "No subfolders" => "Sin subcarpetas",
        // Accent colours
        "Blue" => "Azul",
        "Purple" => "Morado",
        "Pink" => "Rosa",
        "Red" => "Rojo",
        "Orange" => "Naranja",
        "Yellow" => "Amarillo",
        "Green" => "Verde",
        "Graphite" => "Grafito",
        // Kinds and formatting
        "Folder" => "Carpeta",
        "file" => "archivo",
        "image" => "imagen",
        "video" => "video",
        "audio" => "audio",
        "archive" => "comprimido",
        "PDF document" => "Documento PDF",
        "Word document" => "Documento de Word",
        "Spreadsheet" => "Hoja de cálculo",
        "Presentation" => "Presentación",
        "Plain text" => "Texto sin formato",
        "Application" => "Aplicación",
        "Shortcut" => "Acceso directo",
        "Disk image" => "Imagen de disco",
        "Font" => "Fuente",
        "Document" => "Documento",
        "bytes" => "bytes",
        "Today" => "Hoy",
        "Yesterday" => "Ayer",
        "Jan" => "ene",
        "Feb" => "feb",
        "Mar" => "mar",
        "Apr" => "abr",
        "May" => "may",
        "Jun" => "jun",
        "Jul" => "jul",
        "Aug" => "ago",
        "Sep" => "sept",
        "Oct" => "oct",
        "Nov" => "nov",
        "Dec" => "dic",
        _ => return None,
    })
}
