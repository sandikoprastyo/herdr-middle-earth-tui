// Who the sidebar's characters and realms are: the single source for names, icons and wiki text.
"use strict";

const HEROES = [
  {
    key: "gandalf", name: "Gandalf", rare: "Gandalf the White", icon: "🧙", title: "Penyihir, penasihat Persaudaraan Cincin",
    facts: [["Kaum", "Maia (salah satu Istari, para penyihir)"], ["Julukan", "Mithrandir, Si Peziarah Kelabu"], ["Senjata", "Tongkat dan pedang Glamdring"]],
    story: [
      "Gandalf dikirim ke Middle-earth untuk menggerakkan orang-orang melawan Sauron, bukan untuk berkuasa atas mereka. Dia lebih sering membimbing daripada bertarung.",
      "Di Moria dia jatuh saat menahan Balrog di jembatan Khazad-dûm, lalu kembali sebagai Gandalf the White dengan tugas yang lebih besar.",
      "Di menu Inbox, Gandalf adalah tetua yang menjawab note kamu. Karena itu namanya tidak dibagikan ke agent biasa.",
    ],
  },
  {
    key: "aragorn", name: "Aragorn", rare: "King Elessar", icon: "👑", title: "Penjaga Hutan, pewaris takhta Gondor",
    facts: [["Kaum", "Manusia (Dúnedain)"], ["Julukan", "Strider"], ["Senjata", "Andúril, tempaan ulang pedang Narsil"]],
    story: [
      "Keturunan Isildur yang bertahun-tahun hidup sebagai Ranger di alam liar, menjaga orang yang bahkan tidak mengenalnya.",
      "Dia memimpin Persaudaraan Cincin setelah Gandalf jatuh, lalu naik takhta sebagai Raja Elessar dan menikahi Arwen.",
    ],
  },
  {
    key: "frodo", name: "Frodo", rare: "Frodo Elf-friend", icon: "💍", title: "Pembawa Cincin",
    facts: [["Kaum", "Hobbit"], ["Asal", "Bag End, Shire"], ["Senjata", "Sting, pedang peri yang berpendar biru dekat Orc"]],
    story: [
      "Mewarisi Cincin Utama dari Bilbo dan membawanya ke Gunung Doom untuk dimusnahkan.",
      "Beban Cincin itu menggerogotinya sepanjang jalan. Dia sampai karena bertahan, dan karena tidak sendirian.",
    ],
  },
  {
    key: "sam", name: "Sam", rare: "Samwise the Gardener", icon: "🥔", title: "Tukang kebun dan sahabat paling setia",
    facts: [["Kaum", "Hobbit"], ["Nama lengkap", "Samwise Gamgee"], ["Andalan", "Panci, bekal, kentang, dan keras kepala"]],
    story: [
      "Ikut Frodo sebagai tukang kebunnya, lalu jadi alasan perjalanan itu tidak gagal. Di lereng Gunung Doom dia menggendong Frodo.",
      "Pulang ke Shire, menikah dengan Rosie Cotton, dan berkali-kali terpilih jadi Wali Kota.",
    ],
  },
  {
    key: "legolas", name: "Legolas", rare: "Prince Legolas", icon: "🏹", title: "Pangeran peri dari Mirkwood",
    facts: [["Kaum", "Peri (Sindar)"], ["Ayah", "Raja Thranduil"], ["Senjata", "Busur dan pisau kembar"]],
    story: [
      "Pemanah bermata tajam yang mewakili kaum Peri dalam Persaudaraan Cincin.",
      "Persahabatannya dengan Gimli meruntuhkan permusuhan lama antara Peri dan Kurcaci.",
    ],
  },
  {
    key: "gimli", name: "Gimli", rare: "Gimli of Helm's Deep", icon: "🧔", title: "Kurcaci pendekar kapak",
    facts: [["Kaum", "Kurcaci"], ["Ayah", "Glóin"], ["Senjata", "Kapak perang"]],
    story: [
      "Mewakili kaum Kurcaci dalam Persaudaraan Cincin. Di Helm's Deep dia dan Legolas berlomba menghitung Orc yang mereka kalahkan.",
      "Kelak memimpin koloni Kurcaci di Gua Berkilau, Aglarond.",
    ],
  },
  {
    key: "sauron", name: "Sauron", rare: "Annatar", icon: "🔥", title: "Penguasa Kegelapan",
    facts: [["Kaum", "Maia yang berpaling ke kegelapan"], ["Markas", "Barad-dûr, Mordor"], ["Karya", "Cincin Utama"]],
    story: [
      "Musuh utama di The Lord of the Rings. Dia menempa Cincin Utama di Gunung Doom untuk menguasai pemilik cincin-cincin lain.",
      "Dulu pernah tampil rupawan dengan nama Annatar, Sang Pemberi Hadiah, untuk menipu para pandai besi Peri.",
    ],
  },
];

// Order matters: saved spaces remember their realm by position.
const REALMS = [
  {
    key: "shire", name: "Shire", icon: "🌿", title: "Negeri para Hobbit",
    facts: [["Wilayah", "Eriador, barat laut Middle-earth"], ["Penghuni", "Hobbit"]],
    story: ["Perbukitan hijau, kebun, dan rumah berpintu bundar. Tempat yang damai, dan hal yang sebenarnya diperjuangkan Frodo dan Sam."],
  },
  {
    key: "rivendell", name: "Rivendell", icon: "🌄", title: "Rumah perlindungan Elrond",
    facts: [["Nama Peri", "Imladris"], ["Pemimpin", "Elrond"]],
    story: ["Lembah tersembunyi di kaki Pegunungan Berkabut. Tempat singgah, penyembuhan, dan nasihat. Di sinilah Persaudaraan Cincin dibentuk."],
  },
  {
    key: "gondor", name: "Gondor", icon: "🏰", title: "Kerajaan Manusia di selatan",
    facts: [["Ibu kota", "Minas Tirith"], ["Penghuni", "Manusia"]],
    story: ["Benteng utama melawan Mordor. Takhtanya lama dijaga para Wali Negara sampai Aragorn kembali sebagai raja."],
  },
  {
    key: "rohan", name: "Rohan", icon: "🐎", title: "Negeri para penunggang kuda",
    facts: [["Ibu kota", "Edoras"], ["Pemimpin", "Raja Théoden"]],
    story: ["Padang rumput luas milik para Rohirrim. Pasukan berkudanya datang menolong di Helm's Deep dan di depan Minas Tirith."],
  },
  {
    key: "lorien", name: "Lórien", icon: "🍂", title: "Hutan emas Galadriel",
    facts: [["Nama lain", "Lothlórien"], ["Pemimpin", "Galadriel dan Celeborn"]],
    story: [
      "Hutan peri dengan pohon mallorn berdaun emas, tempat waktu terasa berjalan lain. Persaudaraan Cincin beristirahat di sini setelah lolos dari Moria.",
      "Galadriel memberi Frodo sebotol cahaya bintang, Phial of Galadriel.",
    ],
  },
  {
    key: "moria", name: "Moria", icon: "🪨", title: "Kerajaan bawah gunung para Kurcaci",
    facts: [["Nama Kurcaci", "Khazad-dûm"], ["Letak", "Di bawah Pegunungan Berkabut"]],
    story: [
      "Dulu kerajaan Kurcaci paling megah, ditinggalkan setelah mereka menggali terlalu dalam dan membangunkan Balrog.",
      "Persaudaraan Cincin melewatinya, dan di sana Gandalf jatuh.",
    ],
  },
  {
    key: "mordor", name: "Mordor", icon: "🌋", title: "Negeri Sauron",
    facts: [["Penanda", "Gunung Doom dan menara Barad-dûr"], ["Penghuni", "Orc dan pasukan Sauron"]],
    story: ["Tanah tandus berabu yang dipagari pegunungan. Satu-satunya tempat Cincin Utama bisa dimusnahkan."],
  },
];

// The entry a sidebar label such as "🥔 Samwise the Gardener" refers to.
const heroNamed = (label) => HEROES.find((h) => String(label ?? "").endsWith(h.rare) || String(label ?? "").endsWith(h.name));

module.exports = { HEROES, REALMS, heroNamed };
