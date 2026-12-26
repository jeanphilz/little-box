// Emoji and symbols, with the words that find them in English, French, Spanish
// and Portuguese. The first word names the sign.

const LIST = `
😀 smile sourire sonrisa sorriso happy content feliz
😂 joy rire risa riso lol laugh mdr
🤣 rofl rire risa riso laugh floor
😊 blush sourire sonrojo corado happy
😉 wink clin guino piscar
😍 love amour amor eyes yeux coeur
😘 kiss bisou beso beijo
😎 cool lunettes gafas oculos sunglasses
🤔 thinking reflexion pensando think penser
🙄 eyeroll yeux ojos olhos
😅 sweat sueur sudor suor phew ouf
😢 cry pleurer triste llorar chorar sad
😭 sob pleurs llanto choro cry
😡 angry colere enfadado raiva rage
😱 scream peur miedo medo fear
😴 sleep dormir sommeil dormido sono
🤯 mindblown explosion tete cabeza cabeca
🥳 party fete fiesta festa birthday
🤗 hug calin abrazo abraco
🙃 upside envers reves
😬 grimace mueca careta
🤷 shrug bof hausser encoger
🤦 facepalm honte verguenza vergonha
👍 thumbsup pouce pulgar polegar ok yes oui like
👎 thumbsdown pouce pulgar polegar no non
👌 ok parfait perfecto perfeito
👏 clap bravo aplauso palmas
🙏 please merci gracias obrigado pray thanks priere
🤝 handshake accord acuerdo acordo deal
💪 strong muscle force fuerza forca
👋 wave salut hola ola hello bye
🤞 luck chance suerte sorte fingers
✌️ peace paix paz victory
👀 eyes yeux ojos olhos look
🧠 brain cerveau cerebro
❤️ heart coeur corazon coracao love amour amor
💔 broken_heart coeur roto partido
💙 blue_heart bleu azul coeur
💚 green_heart vert verde coeur
💛 yellow_heart jaune amarillo amarelo coeur
💜 purple_heart violet morado roxo coeur
🖤 black_heart noir negro preto coeur
✨ sparkles etincelles brillo brilho magic
⭐ star etoile estrella estrela favorite favori
🔥 fire feu fuego fogo hot
💥 boom explosion colision
💯 hundred cent cien cem perfect
🎉 tada fete fiesta festa party celebration
🎂 cake gateau tarta bolo birthday anniversaire
🎁 gift cadeau regalo presente
🎄 christmas noel navidad natal
🏆 trophy trophee trofeo trofeu win
🥇 gold medaille medalla medalha first
🎯 target cible diana alvo goal
🚀 rocket fusee cohete foguete launch
💡 idea idee bombilla ideia light
🔧 wrench cle llave chave tool fix
🐛 bug insecte bicho insect
🧪 test eprouvette probeta teste
📦 package paquet paquete pacote box
📌 pin epingle chincheta alfinete
📎 paperclip trombone clip clipe attachment
📝 note memo nota write ecrire
📅 calendar calendrier calendario date
⏰ alarm reveil despertador clock horloge
⏳ hourglass sablier reloj ampulheta wait attente
📈 up hausse subida alta chart graphique
📉 down baisse bajada queda chart graphique
💰 money argent dinero dinheiro
💳 card carte tarjeta cartao payment
🛒 cart panier carrito carrinho shopping courses
📞 phone telephone telefono telefone call
📧 email courriel correo mail
🔒 lock cadenas candado cadeado secure
🔑 key cle llave chave password
🔍 search loupe lupa find recherche
🔗 link lien enlace chain chaine
🗑️ trash poubelle papelera lixeira delete
💻 laptop ordinateur portatil computer
📱 mobile telephone movil celular
🎧 headphones casque auriculares fones music
🎵 music musique musica note
📷 camera photo camara foto
🎬 movie film cine filme clap
☕ coffee cafe hot
🍕 pizza
🍺 beer biere cerveza cerveja
🍷 wine vin vino vinho
🥐 croissant
🍎 apple pomme manzana maca
☀️ sun soleil sol sunny
🌙 moon lune luna lua night
🌧️ rain pluie lluvia chuva
❄️ snow neige nieve neve cold froid
🌈 rainbow arc-en-ciel arcoiris
🌍 world monde mundo earth terre
🌹 rose fleur flor flower
🌱 seedling pousse brote planta plant
🐱 cat chat gato
🐶 dog chien perro cachorro
🐧 penguin linux manchot pinguino pinguim
🚗 car voiture coche carro
✈️ plane avion aviao travel voyage
🏠 house maison casa home
🏖️ beach plage playa praia vacances
⚽ football soccer ballon futbol futebol
✅ check valide hecho feito done fait
❌ cross croix cruz no non
⚠️ warning attention aviso alerta
❓ question interrogation pregunta pergunta
❗ exclamation important importante
🚫 forbidden interdit prohibido proibido
♻️ recycle recyclage reciclar
→ arrow fleche flecha seta right droite
← arrow fleche flecha seta left gauche
↑ arrow fleche flecha seta up haut
↓ arrow fleche flecha seta down bas
⇒ implies implique implica arrow
✓ checkmark coche marca
• bullet puce vineta marcador
… ellipsis points suspension puntos reticencias
— emdash tiret raya travessao
– endash tiret guion
« guillemet quote comillas aspas open
» guillemet quote comillas aspas close
° degree degre grado grau
± plusminus plus moins mas mais
× times fois multiplication por
÷ divide division divise
≠ notequal different distinto diferente
≤ lessequal inferieur menor
≥ greaterequal superieur mayor maior
≈ approximately environ aproximado
∞ infinity infini infinito
√ root racine raiz
π pi
µ micro mu
Ω ohm omega
€ euro
£ pound livre libra
¥ yen
© copyright
® registered depose registrado
™ trademark marque marca
§ section paragraphe seccion secao
½ half demi medio meio
² squared carre cuadrado quadrado two
³ cubed cube cubo three
`;

export interface Sign {
  sign: string;
  name: string;
  words: string;
}

let signs: Sign[] | undefined;

/** Read on the first search only. */
export function emoji() {
  signs ??= LIST.trim()
    .split("\n")
    .map((entry) => {
      const [sign, rawName, ...rest] = entry.split(" ");
      const name = rawName.replaceAll("_", " ");
      const words = [name, ...rest].join(" ");
      return { sign, name, words };
    });
  return signs;
}
