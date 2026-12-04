// Textes de la page des réglages. Ceux du menu de l'icône sont dans
// src-tauri/src/i18n.rs. Pour ajouter une langue : un bloc ici, un là-bas, une
// entrée dans `SUPPORTED` (crates/lb-core/src/locale.rs) et dans le sélecteur.

const fr = {
  "home.hint": "Choisissez un module.",
  "nav.home": "Tous les modules",
  "accents.title": "Accents",
  "accents.hint": "Maintenez une lettre, puis choisissez la variante avec les touches 1 à 9.",
  "accents.enabled": "Activer les accents",
  "accents.timing": "Durées",
  "accents.hold": "Maintien avant l'ouverture",
  "accents.autoHide": "Fermer la fenêtre automatiquement",
  "accents.autoHideAfter": "Fermer après",
  "accents.appearance": "Taille de la fenêtre",
  "accents.size": "Taille des lettres et du conteneur",
  "accents.previewLetter": "Lettre de l'aperçu",
  "accents.noVariants": "Aucune variante pour cette lettre avec les langues choisies.",
  "accents.languages": "Langues des accents",
  "accents.languagesHint": "L'ordre des langues cochées donne l'ordre des variantes proposées.",
  "accents.moveUp": "Monter {name}",
  "accents.moveDown": "Descendre {name}",
  "accents.exclusions": "Où ne pas proposer d'accents",
  "accents.fullscreen": "En plein écran (jeux, présentations)",
  "accents.excluded": "Applications exclues, un exécutable par ligne",
  "accents.try": "Essayer",
  "accents.tryPlaceholder": "Maintenez la lettre e…",
  "table.ext": "Latin étendu (comme macOS)",
  "table.nordic": "Langues nordiques",
  "general.title": "Paramètres",
  "general.language": "Langue de l'application",
  "general.languageAuto": "Celle de l'appareil",
  "general.theme": "Thème",
  "general.themeAuto": "Automatique",
  "general.themeLight": "Clair",
  "general.themeDark": "Sombre",
  "general.startup": "À l'ouverture",
  "general.startupWindow": "Afficher la fenêtre",
  "general.startupTray": "Rester dans les icônes cachées",
  "general.autostart": "Démarrer avec l'ordinateur",
  "general.about": "À propos",
  "general.license": "Logiciel libre sous licence MIT.",
  "error.save": "Réglages non enregistrés",
  "error.autostart": "Démarrage automatique impossible",
  "error.engine": "Les accents n'ont pas pu démarrer",
};

export type Key = keyof typeof fr;
type Dictionary = Record<Key, string>;

const en: Dictionary = {
  "home.hint": "Choose a module.",
  "nav.home": "All modules",
  "accents.title": "Accents",
  "accents.hint": "Hold a letter, then pick a variant with keys 1 to 9.",
  "accents.enabled": "Enable accents",
  "accents.timing": "Timing",
  "accents.hold": "Hold before opening",
  "accents.autoHide": "Close the popup automatically",
  "accents.autoHideAfter": "Close after",
  "accents.appearance": "Popup size",
  "accents.size": "Size of the letters and container",
  "accents.previewLetter": "Preview letter",
  "accents.noVariants": "No variant for this letter with the selected languages.",
  "accents.languages": "Accent languages",
  "accents.languagesHint": "The order of the checked languages sets the order of the variants.",
  "accents.moveUp": "Move {name} up",
  "accents.moveDown": "Move {name} down",
  "accents.exclusions": "Where not to offer accents",
  "accents.fullscreen": "In full screen (games, presentations)",
  "accents.excluded": "Excluded apps, one executable per line",
  "accents.try": "Try it",
  "accents.tryPlaceholder": "Hold the letter e…",
  "table.ext": "Extended Latin (like macOS)",
  "table.nordic": "Nordic languages",
  "general.title": "Settings",
  "general.language": "Application language",
  "general.languageAuto": "Device language",
  "general.theme": "Theme",
  "general.themeAuto": "Automatic",
  "general.themeLight": "Light",
  "general.themeDark": "Dark",
  "general.startup": "On launch",
  "general.startupWindow": "Show the window",
  "general.startupTray": "Stay in the hidden icons",
  "general.autostart": "Start with the computer",
  "general.about": "About",
  "general.license": "Free software under the MIT license.",
  "error.save": "Settings not saved",
  "error.autostart": "Could not change automatic start",
  "error.engine": "Accents could not start",
};

const es: Dictionary = {
  "home.hint": "Elige un módulo.",
  "nav.home": "Todos los módulos",
  "accents.title": "Acentos",
  "accents.hint": "Mantén pulsada una letra y elige la variante con las teclas 1 a 9.",
  "accents.enabled": "Activar los acentos",
  "accents.timing": "Tiempos",
  "accents.hold": "Pulsación antes de abrir",
  "accents.autoHide": "Cerrar la ventana automáticamente",
  "accents.autoHideAfter": "Cerrar después de",
  "accents.appearance": "Tamaño de la ventana",
  "accents.size": "Tamaño de las letras y del contenedor",
  "accents.previewLetter": "Letra de la vista previa",
  "accents.noVariants": "No hay variantes para esta letra con los idiomas elegidos.",
  "accents.languages": "Idiomas de los acentos",
  "accents.languagesHint": "El orden de los idiomas marcados define el orden de las variantes.",
  "accents.moveUp": "Subir {name}",
  "accents.moveDown": "Bajar {name}",
  "accents.exclusions": "Dónde no proponer acentos",
  "accents.fullscreen": "En pantalla completa (juegos, presentaciones)",
  "accents.excluded": "Aplicaciones excluidas, un ejecutable por línea",
  "accents.try": "Probar",
  "accents.tryPlaceholder": "Mantén pulsada la letra e…",
  "table.ext": "Latín extendido (como macOS)",
  "table.nordic": "Idiomas nórdicos",
  "general.title": "Ajustes",
  "general.language": "Idioma de la aplicación",
  "general.languageAuto": "El del dispositivo",
  "general.theme": "Tema",
  "general.themeAuto": "Automático",
  "general.themeLight": "Claro",
  "general.themeDark": "Oscuro",
  "general.startup": "Al abrir",
  "general.startupWindow": "Mostrar la ventana",
  "general.startupTray": "Quedarse en los iconos ocultos",
  "general.autostart": "Iniciar con el equipo",
  "general.about": "Acerca de",
  "general.license": "Software libre con licencia MIT.",
  "error.save": "No se guardaron los ajustes",
  "error.autostart": "No se pudo cambiar el inicio automático",
  "error.engine": "Los acentos no pudieron iniciarse",
};

const pt: Dictionary = {
  "home.hint": "Escolha um módulo.",
  "nav.home": "Todos os módulos",
  "accents.title": "Acentos",
  "accents.hint": "Mantenha uma letra pressionada e escolha a variante com as teclas 1 a 9.",
  "accents.enabled": "Ativar os acentos",
  "accents.timing": "Tempos",
  "accents.hold": "Pressão antes de abrir",
  "accents.autoHide": "Fechar a janela automaticamente",
  "accents.autoHideAfter": "Fechar após",
  "accents.appearance": "Tamanho da janela",
  "accents.size": "Tamanho das letras e do contêiner",
  "accents.previewLetter": "Letra da pré-visualização",
  "accents.noVariants": "Nenhuma variante para esta letra com os idiomas escolhidos.",
  "accents.languages": "Idiomas dos acentos",
  "accents.languagesHint": "A ordem dos idiomas marcados define a ordem das variantes.",
  "accents.moveUp": "Subir {name}",
  "accents.moveDown": "Descer {name}",
  "accents.exclusions": "Onde não sugerir acentos",
  "accents.fullscreen": "Em tela cheia (jogos, apresentações)",
  "accents.excluded": "Aplicativos excluídos, um executável por linha",
  "accents.try": "Experimentar",
  "accents.tryPlaceholder": "Mantenha a letra e pressionada…",
  "table.ext": "Latim estendido (como no macOS)",
  "table.nordic": "Línguas nórdicas",
  "general.title": "Configurações",
  "general.language": "Idioma do aplicativo",
  "general.languageAuto": "O do dispositivo",
  "general.theme": "Tema",
  "general.themeAuto": "Automático",
  "general.themeLight": "Claro",
  "general.themeDark": "Escuro",
  "general.startup": "Ao abrir",
  "general.startupWindow": "Mostrar a janela",
  "general.startupTray": "Ficar nos ícones ocultos",
  "general.autostart": "Iniciar com o computador",
  "general.about": "Sobre",
  "general.license": "Software livre sob a licença MIT.",
  "error.save": "Configurações não salvas",
  "error.autostart": "Não foi possível alterar o início automático",
  "error.engine": "Não foi possível iniciar os acentos",
};

const ar: Dictionary = {
  "home.hint": "اختر وحدة.",
  "nav.home": "كل الوحدات",
  "accents.title": "الحروف المشكّلة",
  "accents.hint": "اضغط مطولًا على حرف، ثم اختر شكله بالمفاتيح من 1 إلى 9.",
  "accents.enabled": "تفعيل الحروف المشكّلة",
  "accents.timing": "المدد",
  "accents.hold": "مدة الضغط قبل الفتح",
  "accents.autoHide": "إغلاق النافذة تلقائيًا",
  "accents.autoHideAfter": "الإغلاق بعد",
  "accents.appearance": "حجم النافذة",
  "accents.size": "حجم الحروف والإطار",
  "accents.previewLetter": "حرف المعاينة",
  "accents.noVariants": "لا توجد أشكال لهذا الحرف في اللغات المختارة.",
  "accents.languages": "لغات الحروف",
  "accents.languagesHint": "ترتيب اللغات المحددة يحدد ترتيب الأشكال المقترحة.",
  "accents.moveUp": "رفع {name}",
  "accents.moveDown": "خفض {name}",
  "accents.exclusions": "أين لا تُقترح الحروف",
  "accents.fullscreen": "في وضع ملء الشاشة (الألعاب والعروض)",
  "accents.excluded": "التطبيقات المستثناة، ملف تنفيذي في كل سطر",
  "accents.try": "جرّب",
  "accents.tryPlaceholder": "اضغط مطولًا على الحرف e…",
  "table.ext": "اللاتينية الموسعة (مثل macOS)",
  "table.nordic": "اللغات الإسكندنافية",
  "general.title": "الإعدادات",
  "general.language": "لغة التطبيق",
  "general.languageAuto": "لغة الجهاز",
  "general.theme": "المظهر",
  "general.themeAuto": "تلقائي",
  "general.themeLight": "فاتح",
  "general.themeDark": "داكن",
  "general.startup": "عند الفتح",
  "general.startupWindow": "إظهار النافذة",
  "general.startupTray": "البقاء في الأيقونات المخفية",
  "general.autostart": "التشغيل مع بدء الحاسوب",
  "general.about": "حول",
  "general.license": "برنامج حر برخصة MIT.",
  "error.save": "لم تُحفظ الإعدادات",
  "error.autostart": "تعذر تغيير التشغيل التلقائي",
  "error.engine": "تعذر تشغيل الحروف المشكّلة",
};

const dictionaries: Record<string, Dictionary> = { fr, en, es, pt, ar };

let current = "en";

export function t(key: Key, name = ""): string {
  return (dictionaries[current] ?? en)[key].replace("{name}", name);
}

/** Nom d'une table d'accents (`fr`, `de`, `ext`…) dans la langue de l'interface. */
export function tableName(id: string): string {
  if (id === "ext" || id === "nordic") return t(`table.${id}`);
  const name = new Intl.DisplayNames([current], { type: "language" }).of(id) ?? id;
  return name.charAt(0).toLocaleUpperCase(current) + name.slice(1);
}

/** Applique la langue à tout ce qui porte un attribut `data-i18n*`. */
export function translate(language: string) {
  current = language;
  const root = document.documentElement;
  root.lang = language;
  root.dir = language === "ar" ? "rtl" : "ltr";

  const each = (attribute: string, apply: (element: HTMLElement, text: string) => void) => {
    for (const element of document.querySelectorAll<HTMLElement>(`[${attribute}]`)) {
      apply(element, t(element.getAttribute(attribute) as Key));
    }
  };
  each("data-i18n", (element, text) => (element.textContent = text));
  each("data-i18n-placeholder", (element, text) => element.setAttribute("placeholder", text));
  each("data-i18n-label", (element, text) => {
    element.setAttribute("aria-label", text);
    element.title = text;
  });
}
