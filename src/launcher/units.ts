// "5 km in mi", "72 f to c", "3 go en mo".

interface Unit {
  /** Shown name. */
  name: string;
  factor: number;
  /** For temperatures: value of the base unit at zero. */
  offset?: number;
  aliases: string[];
}

const unit = (name: string, factor: number, aliases = "", offset?: number): Unit => ({
  name,
  factor,
  offset,
  aliases: [name.toLowerCase(), ...aliases.split(" ").filter(Boolean)],
});

/** Units of one kind; the base one has a factor of 1. The first ones are
 * offered when no target is given. */
const GROUPS: Unit[][] = [
  // Length
  [
    unit("km", 1000, "kilometre kilometres kilometer kilometers kilometro kilometros quilometro quilometros"),
    unit("m", 1, "metre metres meter meters metro metros"),
    unit("mi", 1609.344, "mile miles milla millas milha milhas"),
    unit("ft", 0.3048, "foot feet pied pieds pie pies pe pes '"),
    unit("in", 0.0254, 'inch inches pouce pouces pulgada pulgadas polegada polegadas "'),
    unit("cm", 0.01, "centimetre centimetres centimeter centimeters centimetro centimetros"),
    unit("mm", 0.001, "millimetre millimetres millimeter millimeters milimetro milimetros"),
    unit("yd", 0.9144, "yard yards"),
    unit("nmi", 1852, "nautique nautiques"),
  ],
  // Mass
  [
    unit("kg", 1, "kilo kilos kilogram kilograms kilogramme kilogrammes kilogramo kilogramos quilo quilos"),
    unit("lb", 0.45359237, "lbs pound pounds livre livres libra libras"),
    unit("g", 0.001, "gram grams gramme grammes gramo gramos grama gramas"),
    unit("oz", 0.028349523125, "ounce ounces once onces onza onzas onca oncas"),
    unit("t", 1000, "ton tons tonne tonnes tonelada toneladas"),
    unit("mg", 1e-6),
    unit("st", 6.35029318, "stone"),
  ],
  // Temperature
  [
    unit("°C", 1, "c celsius", 0),
    unit("°F", 5 / 9, "f fahrenheit", -160 / 9),
    unit("K", 1, "kelvin", -273.15),
  ],
  // Volume
  [
    unit("L", 1, "litre litres liter liters litro litros"),
    unit("gal", 3.785411784, "gallon gallons galon galones galao galoes"),
    unit("mL", 0.001),
    unit("cL", 0.01),
    unit("m³", 1000, "m3"),
    unit("cup", 0.2365882365, "cups"),
    unit("fl oz", 0.0295735295625, "floz"),
    unit("pt", 0.473176473, "pint pints pinte pintes pinta pintas"),
  ],
  // Speed
  [
    unit("km/h", 1, "kmh kph"),
    unit("mph", 1.609344, "mi/h"),
    unit("m/s", 3.6),
    unit("kn", 1.852, "knot knots noeud noeuds nudo nudos"),
  ],
  // Area
  [
    unit("m²", 1, "m2"),
    unit("ft²", 0.09290304, "ft2 sqft"),
    unit("ha", 10_000, "hectare hectares hectarea hectareas"),
    unit("acre", 4046.8564224, "acres"),
    unit("km²", 1e6, "km2"),
    unit("cm²", 1e-4, "cm2"),
  ],
  // Data
  [
    unit("GB", 1e9, "go"),
    unit("MB", 1e6, "mo"),
    unit("TB", 1e12, "to"),
    unit("GiB", 2 ** 30, "gio"),
    unit("MiB", 2 ** 20, "mio"),
    unit("KB", 1e3, "ko"),
    unit("KiB", 2 ** 10, "kio"),
    unit("TiB", 2 ** 40, "tio"),
    unit("B", 1, "byte bytes octet octets"),
    unit("Mbit", 125_000, "mbits"),
    unit("Gbit", 125_000_000, "gbits"),
  ],
  // Duration
  [
    unit("h", 3600, "hour hours heure heures hora horas"),
    unit("min", 60, "minute minutes minuto minutos"),
    unit("s", 1, "sec second seconds seconde secondes segundo segundos"),
    unit("d", 86_400, "day days jour jours dia dias"),
    unit("week", 604_800, "weeks semaine semaines semana semanas"),
    unit("year", 31_557_600, "years an ans annee annees ano anos"),
  ],
  // Energy
  [
    unit("kWh", 3.6e6),
    unit("kJ", 1000),
    unit("kcal", 4184),
    unit("J", 1, "joule joules"),
    unit("Wh", 3600),
    unit("cal", 4.184),
  ],
  // Pressure
  [
    unit("bar", 1e5, "bars"),
    unit("psi", 6894.757293168),
    unit("hPa", 100, "mbar"),
    unit("atm", 101_325),
    unit("kPa", 1000),
    unit("Pa", 1, "pascal"),
  ],
  // Angle
  [unit("°", Math.PI / 180, "deg degree degrees degre degres grado grados grau graus"), unit("rad", 1, "radian radians")],
];

export interface Conversion {
  value: number;
  unit: string;
  from: string;
}

function plain(text: string) {
  return text
    .toLowerCase()
    .normalize("NFD")
    .replace(/\p{Mn}/gu, "")
    .replace(/œ/g, "oe")
    .replace(/²/g, "2")
    .replace(/³/g, "3")
    .trim();
}

const known = (name: string) => (candidate: Unit) =>
  candidate.aliases.some((alias) => plain(alias) === name);

/** Conversions asked by a query; empty if it is something else. `chosen` tells
 * that the target was written. */
export function convert(query: string): { chosen: boolean; results: Conversion[] } {
  const nothing = { chosen: false, results: [] };
  const parts = /^([+-]?\d[\d\s\u00a0\u202f]*(?:[.,]\d+)?)\s*([^\d\s+*/^()=.,-].*)$/.exec(query.trim());
  if (!parts) return nothing;
  const amount = Number(parts[1].replace(/[\s\u00a0\u202f]/g, "").replace(",", "."));
  const words = plain(parts[2]);
  // "in" is both a word and the inch: the last separator is the one that counts.
  const asked = /^(.+?)\s*(?:->|=>|=|\s(?:to|in|en|vers|a|em|para|into|as|الى)\s)\s*(.+)$/.exec(words);
  const source = asked ? asked[1].trim() : words;
  const group = GROUPS.find((units) => units.some(known(source)));
  const from = group?.find(known(source));
  if (!group || !from || !Number.isFinite(amount)) return nothing;
  const target = asked && group.find(known(asked[2].trim()));
  if (asked && !target) return nothing;
  const base = amount * from.factor + (from.offset ?? 0);
  const targets = target ? [target] : group.filter((other) => other !== from).slice(0, 3);
  return {
    chosen: Boolean(target),
    results: targets.map((to) => ({
      value: (base - (to.offset ?? 0)) / to.factor,
      unit: to.name,
      from: from.name,
    })),
  };
}

/** Rounded to 10 significant digits, so that floating point does not show. */
export function numberText(value: number, language: string, useGrouping = true) {
  const digits = language.startsWith("ar") ? `${language}-u-nu-latn` : language;
  return value.toLocaleString(digits, { maximumSignificantDigits: 10, useGrouping });
}
