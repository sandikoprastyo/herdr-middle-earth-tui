// Who the sidebar's characters and realms are: the single source for names, icons and wiki text.
// Append only: icon code points and saved spaces follow the order. `reserved` heroes advise, so agents never take their names.

export interface Entry {
  key: string;
  name: string;
  icon: string;
  title: string;
  facts: [label: string, value: string][];
  story: string[];
  rare?: string;
  reserved?: boolean;
}

const HEROES: Entry[] = [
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
  {
    key: "boromir", name: "Boromir", icon: "🛡", title: "Panglima Gondor",
    facts: [["Kaum","Manusia"],["Ayah","Denethor, Wali Negara Gondor"],["Andalan","Perisai dan Terompet Gondor"]],
    story: ["Pejuang gagah yang ingin memakai Cincin untuk menyelamatkan negerinya, dan sempat tergoda merebutnya dari Frodo.","Dia menebusnya dengan gugur membela Merry dan Pippin."],
  },
  {
    key: "merry", name: "Merry", icon: "🍺", title: "Hobbit cerdik dari Buckland",
    facts: [["Kaum","Hobbit"],["Nama lengkap","Meriadoc Brandybuck"]],
    story: ["Ikut Frodo karena setia kawan. Di Rohan dia jadi pengawal Raja Théoden.","Bersama Éowyn dia menumbangkan Witch-king di padang Pelennor."],
  },
  {
    key: "pippin", name: "Pippin", icon: "🍄", title: "Hobbit paling muda dan paling iseng",
    facts: [["Kaum","Hobbit"],["Nama lengkap","Peregrin Took"]],
    story: ["Rasa penasarannya sering bikin masalah, termasuk saat mengintip batu Palantír.","Dia tumbuh dewasa sebagai penjaga Menara di Minas Tirith dan menyelamatkan Faramir."],
  },
  {
    key: "arwen", name: "Arwen", icon: "🌟", title: "Bintang Senja kaum Peri",
    facts: [["Kaum","Peri (setengah Peri)"],["Ayah","Elrond"],["Julukan","Undómiel"]],
    story: ["Memilih hidup fana demi bersama Aragorn, lalu menjadi Ratu Gondor."],
  },
  {
    key: "eowyn", name: "Éowyn", icon: "🗡", title: "Perisai Wanita Rohan",
    facts: [["Kaum","Manusia"],["Keluarga","Keponakan Raja Théoden"]],
    story: ["Menyamar sebagai prajurit bernama Dernhelm untuk ikut berperang.","Dialah yang membunuh Witch-king, yang konon tidak bisa dibunuh lelaki mana pun."],
  },
  {
    key: "theoden", name: "Théoden", icon: "🤴", title: "Raja Rohan",
    facts: [["Kaum","Manusia"],["Takhta","Meduseld, Edoras"]],
    story: ["Sempat dilumpuhkan bisikan Gríma, lalu bangkit setelah dibebaskan Gandalf.","Memimpin serbuan berkuda di Pelennor, tempat dia gugur."],
  },
  {
    key: "eomer", name: "Éomer", icon: "🏇", title: "Marsekal Riddermark",
    facts: [["Kaum","Manusia"],["Keluarga","Kakak Éowyn"]],
    story: ["Penunggang kuda tangguh yang menjadi raja Rohan setelah Théoden."],
  },
  {
    key: "bilbo", name: "Bilbo", icon: "📖", title: "Penemu Cincin, penulis kisah",
    facts: [["Kaum","Hobbit"],["Asal","Bag End, Shire"]],
    story: ["Petualangannya ke Erebor diceritakan di The Hobbit. Di jalan itu dia menemukan Cincin.","Menulis kisahnya, lalu menyerahkan Cincin dan Bag End kepada Frodo."],
  },
  {
    key: "saruman", name: "Saruman", icon: "🔮", title: "Penyihir Putih yang berkhianat",
    facts: [["Kaum","Maia (Istari)"],["Markas","Orthanc, Isengard"]],
    story: ["Ketua para penyihir yang tergoda kekuasaan Cincin dan membangun pasukan Uruk-hai.","Kekuatannya runtuh setelah Ent menyerbu Isengard."],
  },
  {
    key: "gollum", name: "Gollum", icon: "🐟", title: "Makhluk yang diperbudak Cincin",
    facts: [["Nama asli","Sméagol"],["Kaum","Mirip Hobbit, sudah lama sekali"]],
    story: ["Menyimpan Cincin ratusan tahun di bawah gunung dan menyebutnya my precious.","Jadi pemandu Frodo menuju Mordor. Pada akhirnya dialah yang membawa Cincin jatuh ke api."],
  },
  {
    key: "elrond", name: "Elrond", icon: "📜", title: "Tuan Rivendell, ahli nasihat", reserved: true,
    facts: [["Kaum","Setengah Peri"],["Rumah","Rivendell"]],
    story: ["Salah satu yang paling bijak di Middle-earth. Dia memimpin rapat yang membentuk Persaudaraan Cincin."],
  },
  {
    key: "galadriel", name: "Galadriel", icon: "✨", title: "Nyonya Lórien", reserved: true,
    facts: [["Kaum","Peri (Noldor)"],["Cincin","Nenya, cincin air"]],
    story: ["Bisa membaca hati orang. Dia ditawari Cincin Utama oleh Frodo dan menolaknya."],
  },
  {
    key: "faramir", name: "Faramir", icon: "🌲", title: "Kapten Ithilien", reserved: true,
    facts: [["Kaum","Manusia"],["Keluarga","Adik Boromir"]],
    story: ["Bertemu Frodo dan memilih tidak mengambil Cincin, berbeda dari kakaknya.","Kemudian menikah dengan Éowyn."],
  },
  {
    key: "treebeard", name: "Treebeard", icon: "🌳", title: "Ent tertua di Fangorn", reserved: true,
    facts: [["Kaum","Ent, penggembala pohon"],["Sifat","Tidak suka buru-buru"]],
    story: ["Lambat memutuskan, tapi begitu marah para Ent meratakan Isengard."],
  },
];

// Order matters: saved spaces remember their realm by position.
const REALMS: Entry[] = [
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
  {
    key: "isengard", name: "Isengard", icon: "🗼", title: "Benteng Saruman",
    facts: [["Menara","Orthanc"]],
    story: ["Lembah berbenteng yang dijadikan bengkel perang oleh Saruman, lalu ditenggelamkan para Ent."],
  },
  {
    key: "fangorn", name: "Fangorn", icon: "🌳", title: "Hutan para Ent",
    facts: [["Penjaga","Treebeard"]],
    story: ["Hutan tua yang lebat di kaki Pegunungan Berkabut. Merry dan Pippin bertemu Treebeard di sini."],
  },
  {
    key: "bree", name: "Bree", icon: "🍺", title: "Kota persinggahan",
    facts: [["Penginapan","The Prancing Pony"]],
    story: ["Desa tempat Manusia dan Hobbit hidup berdampingan. Frodo pertama kali bertemu Strider di sini."],
  },
  {
    key: "helmsdeep", name: "Helm's Deep", icon: "🧱", title: "Benteng pertahanan Rohan",
    facts: [["Benteng","Hornburg"]],
    story: ["Di sini rakyat Rohan bertahan dari puluhan ribu Uruk-hai sampai bantuan tiba saat fajar."],
  },
  {
    key: "minastirith", name: "Minas Tirith", icon: "🏯", title: "Kota Putih Gondor",
    facts: [["Bentuk","Tujuh tingkat tembok"]],
    story: ["Ibu kota Gondor yang dikepung Mordor dan diselamatkan pasukan Rohan serta Aragorn."],
  },
  {
    key: "mountdoom", name: "Mount Doom", icon: "🔥", title: "Gunung tempat Cincin ditempa",
    facts: [["Nama Peri","Orodruin"]],
    story: ["Kawah apinya satu-satunya tempat Cincin Utama bisa dihancurkan."],
  },
  {
    key: "erebor", name: "Erebor", icon: "⛰", title: "Gunung Sunyi",
    facts: [["Penguasa","Para Kurcaci"]],
    story: ["Kerajaan Kurcaci penuh harta yang pernah direbut naga Smaug, lalu direbut kembali."],
  },
  {
    key: "mirkwood", name: "Mirkwood", icon: "🕷", title: "Hutan gelap tempat tinggal Legolas",
    facts: [["Raja","Thranduil"]],
    story: ["Hutan raksasa yang dipenuhi laba-laba. Peri Hutan tinggal di bagian utaranya."],
  },
];

// The entry a sidebar label such as "🥔 Samwise the Gardener" refers to.
const heroNamed = (label: unknown) => HEROES.find((h) => [h.rare, h.name].some((n) => n && String(label ?? "").endsWith(n)));

export { HEROES, REALMS, heroNamed };
