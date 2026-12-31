//! Librerías de instrumentos: catálogo propio de QUANTUM con paquetes SFZ de licencia libre
//! (CC0, Unlicense, CC-BY y CC-BY-SA), su descarga, su instalación y la búsqueda de su archivo .sfz.
//! Los paquetes se descargan de sus repositorios originales; los CC-BY piden mostrar su crédito.
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

pub struct Paquete {
    pub id: &'static str,
    pub nombre: &'static str,
    pub autor: &'static str,
    pub licencia: &'static str,
    /// Crédito que pide la licencia (vacío si no hace falta).
    pub credito: &'static str,
    pub categoria: &'static str,
    pub descripcion: &'static str,
    pub url: &'static str,
    pub bytes: u64,
}

pub const CATALOGO: [Paquete; 53] = [
    Paquete {
        id: "upright-piano-kw",
        nombre: "Upright Piano KW",
        autor: "FreePats",
        licencia: "CC0-1.0",
        credito: "",
        categoria: "Pianos",
        descripcion: "Piano vertical Kawai, liviano (estéreo, dos capas de fuerza)",
        url: "https://freepats.zenvoid.org/Piano/UprightPianoKW/UprightPianoKW-SFZ+FLAC-20220221.7z",
        bytes: 33294287,
    },
    Paquete {
        id: "headroom-piano",
        nombre: "Headroom Piano",
        autor: "Bengt Nilsson",
        licencia: "CC-BY-4.0",
        credito: "Headroom Piano por Bengt Nilsson, conversión SFZ de kinwie (CC-BY-4.0)",
        categoria: "Pianos",
        descripcion: "Piano de cola Yamaha C3, dos micrófonos",
        url: "https://github.com/sfzinstruments/BengtNilsson.HeadroomPiano/archive/2a7df3f7252227a3484202c1d61bc1bfe352a971.zip",
        bytes: 140565416,
    },
    Paquete {
        id: "osiris-piano",
        nombre: "Osiris Piano",
        autor: "Versilian Studios y Karoryfer",
        licencia: "CC0-1.0",
        credito: "",
        categoria: "Pianos",
        descripcion: "Piano con una corda, pedal y tres micrófonos",
        url: "https://github.com/sfzinstruments/Osiris_Piano/releases/download/v0.925/Osiris_Piano_0925.zip",
        bytes: 458671376,
    },
    Paquete {
        id: "scarypiano",
        nombre: "Scarypiano",
        autor: "Karoryfer Samples",
        licencia: "CC0-1.0",
        credito: "",
        categoria: "Pianos",
        descripcion: "Piano de dominio público, deformado",
        url: "https://github.com/sfzinstruments/karoryfer.scarypiano/releases/download/v1.002/Karoryfer.Scarypiano.v1.002.zip",
        bytes: 359098429,
    },
    Paquete {
        id: "big-rusty-drums",
        nombre: "Big Rusty Drums",
        autor: "Karoryfer Samples",
        licencia: "CC0-1.0",
        credito: "",
        categoria: "Baterías",
        descripcion: "Batería polaca de los 80, de tamaño grande",
        url: "https://github.com/sfzinstruments/karoryfer.big-rusty-drums/releases/download/v1.100/Big_Rusty_Drums_1100.zip",
        bytes: 619600370,
    },
    Paquete {
        id: "drs-kit",
        nombre: "DRS Kit",
        autor: "DrumGizmo",
        licencia: "CC-BY-4.0",
        credito: "DRS Kit por el equipo de DrumGizmo y Jes Eiler (DRS Drums); conversión SFZ de kinwie (CC-BY-4.0)",
        categoria: "Baterías",
        descripcion: "Batería artesanal DRS, versión estéreo",
        url: "https://github.com/sfzinstruments/DrumGizmo.DRSKit/archive/b01448990a31f722542f1812e56159a97a6a2a82.zip",
        bytes: 755269776,
    },
    Paquete {
        id: "frankensnare",
        nombre: "Frankensnare",
        autor: "Karoryfer Samples",
        licencia: "CC0-1.0",
        credito: "",
        categoria: "Baterías",
        descripcion: "Solo cajas (no es una batería completa): 30 cajas de todos los tamaños",
        url: "https://github.com/sfzinstruments/karoryfer.frankensnare/releases/download/v2.100/Frankensnare_2100.zip",
        bytes: 365639598,
    },
    Paquete {
        id: "gogodze-phu-vol-ii",
        nombre: "Gogodze Phu Vol. II",
        autor: "Karoryfer Samples",
        licencia: "CC0-1.0",
        credito: "",
        categoria: "Baterías",
        descripcion: "Bombo, caja, toms y hi-hat con fidelidad variable",
        url: "https://github.com/sfzinstruments/karoryfer.gogodze-phu-vol-ii/releases/download/v1.001/Karoryfer_Gogodze_Phu_vol_II.v1.001.zip",
        bytes: 139517148,
    },
    Paquete {
        id: "muldjord-kit",
        nombre: "Muldjord Kit",
        autor: "Lars Muldjord",
        licencia: "CC-BY-4.0",
        credito: "Muldjord Kit por Lars Muldjord (DrumGizmo); conversión SFZ de kinwie (CC-BY-4.0)",
        categoria: "Baterías",
        descripcion: "Batería completa Tama Superstar",
        url: "https://github.com/sfzinstruments/DrumGizmo.MuldjordKit/archive/fc165714974aa843125ce88597f341b31376e1d5.zip",
        bytes: 346255411,
    },
    Paquete {
        id: "naked-drums",
        nombre: "Naked Drums",
        autor: "Wilkinson Audio",
        licencia: "CC-BY-4.0",
        credito: "Naked Drums por Wilkinson Audio, conversión SFZ de kinwie (CC-BY-4.0)",
        categoria: "Baterías",
        descripcion: "Yamaha Recording Custom con muchos micrófonos",
        url: "https://github.com/sfzinstruments/WilkinsonAudio.NakedDrums/archive/407732a548606ac715ad8f3fbac63d9f4df77c0d.zip",
        bytes: 1283095413,
    },
    Paquete {
        id: "sams-sonor",
        nombre: "Sam's Sonor",
        autor: "Sam Greene",
        licencia: "CC-BY-SA-4.0",
        credito: "Sam's Sonor por Sam Greene, conversión SFZ de kinwie (CC-BY-SA-4.0)",
        categoria: "Baterías",
        descripcion: "Batería Sonor Force 3001 con redobles",
        url: "https://github.com/sfzinstruments/SamsSonor/archive/ef3e32058924ed1c3335e86d03094d3f310a9104.zip",
        bytes: 36203868,
    },
    Paquete {
        id: "swirly-drums",
        nombre: "Swirly Drums",
        autor: "Karoryfer Samples",
        licencia: "CC0-1.0",
        credito: "",
        categoria: "Baterías",
        descripcion: "Batería punk e indie con escobillas",
        url: "https://github.com/sfzinstruments/karoryfer.swirly-drums/releases/download/v1.104/Swirly.Drums_1104.zip",
        bytes: 868594745,
    },
    Paquete {
        id: "the-hat-with-the-phat",
        nombre: "The Hat With The Phat",
        autor: "Karoryfer Samples",
        licencia: "CC0-1.0",
        credito: "",
        categoria: "Baterías",
        descripcion: "Solo hi-hat (no es una batería completa): gigante, hecho con dos rides",
        url: "https://github.com/sfzinstruments/Karoryfer.TheHatWithThePhat/releases/download/v1.001/The.Hat.With.The.Phat.bank.zip",
        bytes: 666069141,
    },
    Paquete {
        id: "tr808-fischer",
        nombre: "TR-808",
        autor: "Michael Fischer",
        licencia: "CC0-1.0",
        credito: "",
        categoria: "Baterías",
        descripcion: "Caja de ritmos TR-808: la batería completa y cada pieza en varios ajustes",
        url: "https://github.com/tidalcycles/sounds-tr808-fischer/archive/85fbecf1bec32553395625ea659e2a56dfd7c0e1.zip",
        bytes: 7514792,
    },
    Paquete {
        id: "unruly-drums",
        nombre: "Unruly Drums",
        autor: "Karoryfer Samples",
        licencia: "CC0-1.0",
        credito: "",
        categoria: "Baterías",
        descripcion: "Batería donde cada tambor tiene bordonero",
        url: "https://github.com/sfzinstruments/karoryfer.unruly-drums/releases/download/v1.100/Unruly_Drums_1100.zip",
        bytes: 676343466,
    },
    Paquete {
        id: "virtuosity-drums",
        nombre: "Virtuosity Drums",
        autor: "Versilian Studios y Karoryfer",
        licencia: "CC0-1.0",
        credito: "",
        categoria: "Baterías",
        descripcion: "Batería de jazz con seis micrófonos",
        url: "https://github.com/sfzinstruments/virtuosity_drums/releases/download/v0.925/Virtuosity_Drums_v0.925.zip",
        bytes: 1227151376,
    },
    Paquete {
        id: "body-percussion",
        nombre: "Body Percussion",
        autor: "D. Smolken",
        licencia: "CC0-1.0",
        credito: "",
        categoria: "Percusión",
        descripcion: "Palmas, pisadas y golpes con varias capas",
        url: "https://github.com/sfzinstruments/body_percussion/archive/4ac9d8966679c648b62fa10a188179e186b97f24.zip",
        bytes: 39120945,
    },
    Paquete {
        id: "dim-cabasa",
        nombre: "Dim Cabasa",
        autor: "kinwie",
        licencia: "CC-BY-4.0",
        credito: "Dim Cabasa por kinwie, tocada por Dimas Syah (CC-BY-4.0)",
        categoria: "Percusión",
        descripcion: "Cabasa: 250 golpes secos en 24 bits",
        url: "https://github.com/sfzinstruments/kinwie.dim-cabasa/archive/016457e51a3e6558ab49676789260b54ff52ff1b.zip",
        bytes: 10825373,
    },
    Paquete {
        id: "gogodze-phu-vol-i",
        nombre: "Gogodze Phu Vol. I",
        autor: "Karoryfer Samples",
        licencia: "CC0-1.0",
        credito: "",
        categoria: "Percusión",
        descripcion: "Tambores bobobo de Ghana y un cajón",
        url: "https://github.com/sfzinstruments/karoryfer.gogodze-phu-vol-i/releases/download/v1.001/Karoryfer.Gogodze_Phu_vol_I.v1.001.zip",
        bytes: 31249753,
    },
    Paquete {
        id: "steel-drum",
        nombre: "Steel Drum",
        autor: "Jeff Learman",
        licencia: "Unlicense",
        credito: "",
        categoria: "Percusión",
        descripcion: "Steel drum tenor en do, cinco capas",
        url: "https://github.com/sfzinstruments/jlearman.SteelDrum/archive/dc15a36ad69a43b0d240fcbd0cc78fbc61b2b47e.zip",
        bytes: 39763772,
    },
    Paquete {
        id: "big-little-bass",
        nombre: "Big Little Bass",
        autor: "Karoryfer Samples",
        licencia: "CC0-1.0",
        credito: "",
        categoria: "Bajos",
        descripcion: "Bajo semihueco tocado en la parte alta del mástil",
        url: "https://github.com/sfzinstruments/karoryfer.big-little-bass/releases/download/v1.000/Big_Little_Bass_1000.zip",
        bytes: 263554264,
    },
    Paquete {
        id: "black-and-blue-basses",
        nombre: "Black And Blue Basses",
        autor: "Karoryfer Samples",
        licencia: "CC0-1.0",
        credito: "",
        categoria: "Bajos",
        descripcion: "Dos bajos eléctricos muy detallados",
        url: "https://github.com/sfzinstruments/karoryfer.black-and-blue-basses/releases/download/v1.002/Black_And_Blue_Basses_1002.zip",
        bytes: 1008690586,
    },
    Paquete {
        id: "smolken-double-bass",
        nombre: "Double Bass",
        autor: "D. Smolken",
        licencia: "CC0-1.0",
        credito: "",
        categoria: "Bajos",
        descripcion: "Contrabajo de 1958 con arco y pizzicato",
        url: "https://github.com/sfzinstruments/dsmolken.double-bass/releases/download/v1.001/DSmolken.double_bass.v1.001.zip",
        bytes: 265232156,
    },
    Paquete {
        id: "ergo-eub",
        nombre: "Ergo",
        autor: "Karoryfer Samples",
        licencia: "CC0-1.0",
        credito: "",
        categoria: "Bajos",
        descripcion: "Contrabajo eléctrico Ergo",
        url: "https://github.com/sfzinstruments/karoryfer.ergo/releases/download/v1.001/Karoryfer.Ergo_EUB.v1.001.zip",
        bytes: 200612492,
    },
    Paquete {
        id: "fashionbass",
        nombre: "Fashionbass",
        autor: "Karoryfer Samples",
        licencia: "CC0-1.0",
        credito: "",
        categoria: "Bajos",
        descripcion: "Bajo eléctrico con ruidos de cuerda al soltar",
        url: "https://github.com/sfzinstruments/karoryfer.fashionbass/releases/download/v1.001/Karoryfer.Fashionbass.v1.001.zip",
        bytes: 316328061,
    },
    Paquete {
        id: "growlybass",
        nombre: "Growlybass",
        autor: "Karoryfer Samples",
        licencia: "CC0-1.0",
        credito: "",
        categoria: "Bajos",
        descripcion: "Jazz Bass tocado con suciedad",
        url: "https://github.com/sfzinstruments/karoryfer.growlybass/releases/download/v1.002/Karoryfer.Growlybass.v1.002.zip",
        bytes: 167454256,
    },
    Paquete {
        id: "meatbass",
        nombre: "Meatbass",
        autor: "Karoryfer Samples",
        licencia: "CC0-1.0",
        credito: "",
        categoria: "Bajos",
        descripcion: "Contrabajo de 1958 con arco y pulsado",
        url: "https://github.com/sfzinstruments/karoryfer.meatbass/releases/download/v1.001/Karoryfer.Meatbass.v1.001.zip",
        bytes: 255425351,
    },
    Paquete {
        id: "pastabass",
        nombre: "Pastabass",
        autor: "Karoryfer Samples",
        licencia: "CC0-1.0",
        credito: "",
        categoria: "Bajos",
        descripcion: "Bass VI con cuerdas entorchadas y lisas",
        url: "https://github.com/sfzinstruments/karoryfer.pastabass/releases/download/v1.101/Karoryfer.Pastabass.v1.101.zip",
        bytes: 315271331,
    },
    Paquete {
        id: "sneakybass",
        nombre: "Sneakybass",
        autor: "Karoryfer Samples",
        licencia: "CC0-1.0",
        credito: "",
        categoria: "Bajos",
        descripcion: "Contrabajo en pizzicato muy suave",
        url: "https://github.com/sfzinstruments/karoryfer.sneakybass/releases/download/v1.000/Sneakybass_v1.000.zip",
        bytes: 340462855,
    },
    Paquete {
        id: "swagbass",
        nombre: "Swagbass",
        autor: "Karoryfer Samples",
        licencia: "CC0-1.0",
        credito: "",
        categoria: "Bajos",
        descripcion: "Bajo eléctrico con acabado de tela",
        url: "https://github.com/sfzinstruments/karoryfer.swagbass/releases/download/v1.001/Karoryfer.Swagbass.v1.001.zip",
        bytes: 144579232,
    },
    Paquete {
        id: "spanish-classical-guitar",
        nombre: "Spanish Classical Guitar",
        autor: "FreePats",
        licencia: "CC0-1.0",
        credito: "",
        categoria: "Guitarras",
        descripcion: "Guitarra criolla de nylon, liviana",
        url: "https://freepats.zenvoid.org/Guitar/SpanishClassicalGuitar/SpanishClassicalGuitar-SFZ+FLAC-20190618.7z",
        bytes: 4713892,
    },
    Paquete {
        id: "black-and-green-guitars",
        nombre: "Black And Green Guitars",
        autor: "Karoryfer Samples",
        licencia: "CC0-1.0",
        credito: "",
        categoria: "Guitarras",
        descripcion: "Guitarras eléctricas Gretsch y Höfner",
        url: "https://github.com/sfzinstruments/karoryfer.black-and-green-guitars/releases/download/v1.000/Karoryfer_Black_And_Green_Guitars_1000.zip",
        bytes: 481838512,
    },
    Paquete {
        id: "emilyguitar",
        nombre: "Emilyguitar",
        autor: "Karoryfer Samples",
        licencia: "CC0-1.0",
        credito: "",
        categoria: "Guitarras",
        descripcion: "Guitarra eléctrica Epiphone",
        url: "https://github.com/sfzinstruments/karoryfer.emilyguitar/releases/download/v1.001/Karoryfer.Emilyguitar.v1.001.zip",
        bytes: 103484350,
    },
    Paquete {
        id: "ganjo",
        nombre: "Ganjo",
        autor: "itsclipping",
        licencia: "CC0-1.0",
        credito: "",
        categoria: "Guitarras",
        descripcion: "Guitarra-banjo de seis cuerdas, punteo y rasgueo",
        url: "https://github.com/sfzinstruments/ganjo/releases/download/v1.000/ganjo-v1.000.zip",
        bytes: 24314117,
    },
    Paquete {
        id: "shinyguitar",
        nombre: "Shinyguitar",
        autor: "Karoryfer Samples",
        licencia: "CC0-1.0",
        credito: "",
        categoria: "Guitarras",
        descripcion: "Guitarra archtop",
        url: "https://github.com/sfzinstruments/karoryfer.shinyguitar/releases/download/v1.002/Karoryfer.Shinyguitar.v1.002.zip",
        bytes: 368411844,
    },
    Paquete {
        id: "aliexpress-erhu",
        nombre: "AliExpress Erhu",
        autor: "Karoryfer Samples",
        licencia: "CC0-1.0",
        credito: "",
        categoria: "Cuerdas",
        descripcion: "Erhu chino: notas largas, cortas, sul tasto y marcato",
        url: "https://github.com/sfzinstruments/aliexpress-erhu/releases/download/v1.000/aliexpress-erhu_v1000.zip",
        bytes: 81597246,
    },
    Paquete {
        id: "cello",
        nombre: "Cello",
        autor: "Karoryfer Samples y bigcat",
        licencia: "CC0-1.0",
        credito: "",
        categoria: "Cuerdas",
        descripcion: "Chelo: sostenidos, staccato y pizzicato",
        url: "https://github.com/sfzinstruments/karoryfer-bigcat.cello/releases/download/v1.001/Karoryfer_Bigcat_cello.v1.001.zip",
        bytes: 132605500,
    },
    Paquete {
        id: "cithara-barbarica",
        nombre: "Cithara Barbarica",
        autor: "Karoryfer Samples",
        licencia: "CC0-1.0",
        credito: "",
        categoria: "Cuerdas",
        descripcion: "Lira medieval de diez cuerdas, pulsada y apagada",
        url: "https://github.com/sfzinstruments/cithara-barbarica/releases/download/v1.000/cithara-barbarica_v1000.zip",
        bytes: 176634198,
    },
    Paquete {
        id: "horse-pulse",
        nombre: "Horse Pulse",
        autor: "Karoryfer Samples",
        licencia: "CC0-1.0",
        credito: "",
        categoria: "Cuerdas",
        descripcion: "Tagelharpa baja en pizzicato",
        url: "https://github.com/sfzinstruments/Karoryfer.HorsePulse/releases/download/v1.000/Karoryfer_Horse_Pulse_1000.zip",
        bytes: 147505176,
    },
    Paquete {
        id: "hungarian-zither",
        nombre: "Hungarian Zither",
        autor: "Karoryfer Samples",
        licencia: "CC0-1.0",
        credito: "",
        categoria: "Cuerdas",
        descripcion: "Cítara húngara en sol, rasgueo y melodía",
        url: "https://github.com/sfzinstruments/hungarian_zither/releases/download/v1.001/hungarian_prime_zither_1001.zip",
        bytes: 176636805,
    },
    Paquete {
        id: "bear-sax",
        nombre: "Bear Sax",
        autor: "Karoryfer Samples",
        licencia: "CC0-1.0",
        credito: "",
        categoria: "Vientos",
        descripcion: "Saxo barítono Conn de 1926",
        url: "https://github.com/sfzinstruments/karoryfer.bear-sax/releases/download/v1.004/Karoryfer.Bear_Sax.v1.004.zip",
        bytes: 131505201,
    },
    Paquete {
        id: "ixox-flute",
        nombre: "Ixox Flute",
        autor: "Xavier Hosxe",
        licencia: "CC-BY-4.0",
        credito: "Ixox Flute por Xavier Hosxe, conversión SFZ de kinwie (CC-BY-4.0)",
        categoria: "Vientos",
        descripcion: "Flauta en loop",
        url: "https://github.com/sfzinstruments/Ixox.Flute/archive/0cc54468bb0d2d9b32921958585caad65ba8df21.zip",
        bytes: 9538321,
    },
    Paquete {
        id: "solo-sax",
        nombre: "MTG Solo Sax",
        autor: "Music Technology Group",
        licencia: "CC-BY-4.0",
        credito: "Solo Saxophones por el Music Technology Group (Universitat Pompeu Fabra); conversión SFZ de kinwie (CC-BY-4.0)",
        categoria: "Vientos",
        descripcion: "Saxos soprano, alto, tenor y barítono",
        url: "https://github.com/sfzinstruments/MTG.SoloSax/archive/b494d256549b3d088fdec176ce82867f8a1f58b2.zip",
        bytes: 105062187,
    },
    Paquete {
        id: "squidpipes",
        nombre: "Squidpipes",
        autor: "Karoryfer Samples",
        licencia: "CC0-1.0",
        credito: "",
        categoria: "Vientos",
        descripcion: "Gaita experimental",
        url: "https://github.com/sfzinstruments/karoryfer.squidpipes/releases/download/v1.001/karoryfer.squidpipes-v1.001.zip",
        bytes: 44187394,
    },
    Paquete {
        id: "war-tuba",
        nombre: "War Tuba",
        autor: "Karoryfer Samples",
        licencia: "CC0-1.0",
        credito: "",
        categoria: "Vientos",
        descripcion: "Tuba",
        url: "https://github.com/sfzinstruments/karoryfer.war-tuba/releases/download/v1.002/Karoryfer_War_Tuba_v1002.zip",
        bytes: 109135588,
    },
    Paquete {
        id: "weresax",
        nombre: "Weresax",
        autor: "Karoryfer Samples",
        licencia: "CC0-1.0",
        credito: "",
        categoria: "Vientos",
        descripcion: "Saxo alto",
        url: "https://github.com/sfzinstruments/karoryfer.weresax/releases/download/v1.003/Karoryfer.Weresax.v.1.003.zip",
        bytes: 197565664,
    },
    Paquete {
        id: "caveman-cosmonaut",
        nombre: "Caveman Cosmonaut",
        autor: "Karoryfer Samples",
        licencia: "CC0-1.0",
        credito: "",
        categoria: "Sintes",
        descripcion: "Órgano de transistores convertido en sinte analógico",
        url: "https://github.com/sfzinstruments/karoryfer.caveman-cosmonaut/releases/download/v1.001/Karoryfer.Caveman_Cosmonaut.v1.001.zip",
        bytes: 97546345,
    },
    Paquete {
        id: "cowsynth",
        nombre: "Cowsynth",
        autor: "Karoryfer Samples",
        licencia: "CC0-1.0",
        credito: "",
        categoria: "Sintes",
        descripcion: "Sinte hecho con grabaciones de vacas",
        url: "https://github.com/sfzinstruments/karoryfer.cowsynth/releases/download/v1.001/Karoryfer.Cowsynth.v1.001.zip",
        bytes: 14072509,
    },
    Paquete {
        id: "string-cyborgs",
        nombre: "String Cyborgs",
        autor: "Karoryfer Samples",
        licencia: "CC0-1.0",
        credito: "",
        categoria: "Sintes",
        descripcion: "Cuerdas frotadas usadas como osciladores",
        url: "https://github.com/sfzinstruments/karoryfer.string-cyborgs/releases/download/v1.001/Karoryfer.String_Cyborgs.v1.001.zip",
        bytes: 63765812,
    },
    Paquete {
        id: "zamenhof-stickmusterstuch-error",
        nombre: "Zamenhof Error",
        autor: "Karoryfer Samples",
        licencia: "CC0-1.0",
        credito: "",
        categoria: "Sintes",
        descripcion: "Dos instrumentos lo-fi con fallas",
        url: "https://github.com/sfzinstruments/zamenhof_stickmusterstuch_error/releases/download/v1.000/Zamenhof_Stickmusterstuch_Error.Eins_and_Zwei.v1.000.zip",
        bytes: 79010316,
    },
    Paquete {
        id: "272-merry-orks",
        nombre: "272 Merry Orks",
        autor: "Karoryfer Samples",
        licencia: "CC0-1.0",
        credito: "",
        categoria: "Voces",
        descripcion: "Voces guturales y efectos de monstruo",
        url: "https://github.com/sfzinstruments/karoryfer.272-merry-orks/releases/download/v1.001/Karoryfer.272_Merry_Orks.v1.001.zip",
        bytes: 40439723,
    },
    Paquete {
        id: "stargate-sample-pack",
        nombre: "Stargate Sample Pack",
        autor: "Comunidad Stargate DAW",
        licencia: "CC0-1.0",
        credito: "",
        categoria: "Variado",
        descripcion: "Sonidos sueltos: una batería completa y un instrumento por carpeta",
        url: "https://github.com/stargatedaw/stargate-sample-pack/archive/dbfd6ec52d4ed53b60bdbea5fc6adf295127c027.zip",
        bytes: 197458267,
    },
    Paquete {
        id: "libre-sample-pack",
        nombre: "The Libre Sample Pack",
        autor: "Músicos de software libre",
        licencia: "CC0-1.0",
        credito: "",
        categoria: "Variado",
        descripcion: "Sonidos sueltos (sintes, acordes, voces, efectos): una batería completa y un instrumento por carpeta",
        url: "https://github.com/TheSmallTeaBoi/the-libre-sample-pack/archive/23c02341707128162fc875e622f41b6af921fed3.zip",
        bytes: 378863318,
    },
];

/// Carpeta de datos de QUANTUM (la misma que usa la app actual).
fn datos() -> PathBuf {
    let casa = || {
        PathBuf::from(
            std::env::var(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).unwrap_or_default(),
        )
    };
    let var = |v: &str| {
        std::env::var_os(v)
            .filter(|x| !x.is_empty())
            .map(PathBuf::from)
    };
    if cfg!(windows) {
        var("LOCALAPPDATA").unwrap_or_else(casa).join("Quantum DAW")
    } else if cfg!(target_os = "macos") {
        casa().join("Library/Application Support/Quantum DAW")
    } else {
        var("XDG_DATA_HOME")
            .unwrap_or_else(|| casa().join(".local/share"))
            .join("quantum-daw")
    }
}

pub fn carpeta(id: &str) -> PathBuf {
    datos().join("librerias").join(id)
}

/// Archivos .sfz de una carpeta (recursivo), los menos profundos primero.
fn sfz_en(dir: &Path) -> Vec<PathBuf> {
    let mut todos = Vec::new();
    let mut pendientes = vec![dir.to_path_buf()];
    while let Some(d) = pendientes.pop() {
        let Ok(leido) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in leido.flatten() {
            let p = e.path();
            if p.is_dir() {
                pendientes.push(p);
            } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("sfz")) {
                todos.push(p);
            }
        }
    }
    todos.sort_by_key(|p| (p.components().count(), p.to_string_lossy().to_lowercase()));
    todos
}

/// El .sfz principal de una librería instalada.
pub fn sfz(id: &str) -> Option<PathBuf> {
    principal(sfz_en(&carpeta(id)))
}

/// El principal de una lista de .sfz (los menos profundos primero): el primero, salvo que al mismo
/// nivel haya una carpeta «Stereo». Hay baterías que traen el kit completo ahí y, en otras carpetas,
/// cada micrófono por separado.
fn principal(archivos: Vec<PathBuf>) -> Option<PathBuf> {
    let nivel = archivos.first()?.components().count();
    let completo = archivos.iter().take_while(|p| p.components().count() == nivel).position(|p| p.parent().and_then(Path::file_name).is_some_and(|d| d.eq_ignore_ascii_case("stereo")));
    archivos.into_iter().nth(completo.unwrap_or(0))
}

/// Cómo está puesta una librería en una pista: cuál de sus instrumentos (vacío: el primero), los
/// controles que se movieron y su volumen.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ajuste {
    pub programa: String,
    pub controles: engine::Controles,
    pub volumen: Option<f32>,
}

impl Ajuste {
    /// Para guardar en la canción: `id|p=archivo.sfz|100=5|v=0.8`.
    pub fn texto(&self, id: &str) -> String {
        let mut t = id.to_string();
        if !self.programa.is_empty() {
            t += &format!("|p={}", self.programa);
        }
        for (n, v) in &self.controles {
            t += &format!("|{n}={v}");
        }
        if let Some(v) = self.volumen {
            t += &format!("|v={v}");
        }
        t
    }

    /// El id y el ajuste de lo que escribió `texto`.
    pub fn leer(t: &str) -> (&str, Self) {
        let mut partes = t.split('|');
        let id = partes.next().unwrap_or("");
        let mut a = Self::default();
        for (k, v) in partes.filter_map(|p| p.split_once('=')) {
            match (k, v.parse::<f32>().ok().filter(|v| v.is_finite())) {
                ("p", _) => a.programa = v.to_string(),
                ("v", Some(v)) => a.volumen = Some(v.clamp(0.0, 8.0)),
                (n, Some(v)) => {
                    if let Ok(n) = n.parse() {
                        a.controles.insert(n, v.clamp(0.0, 127.0));
                    }
                }
                _ => {}
            }
        }
        (id, a)
    }

    /// El .sfz que toca de la librería `id` (si el elegido ya no está, el principal).
    pub fn sfz(&self, id: &str) -> Option<PathBuf> {
        let principal = sfz(id)?;
        // Solo un archivo de la misma carpeta (lo que dice una canción no puede salir de ahí).
        if self.programa.is_empty() || self.programa.contains(['/', '\\']) {
            return Some(principal);
        }
        Some(principal.with_file_name(&self.programa)).filter(|p| p.is_file()).or(Some(principal))
    }
}

/// Los instrumentos que trae una librería instalada: archivo y nombre. Son los .sfz de la carpeta
/// del principal que ningún otro incluye (los incluidos son partes, no instrumentos).
pub fn programas(id: &str) -> Vec<(String, String)> {
    // Se recuerdan: la ventana del instrumento los pide muchas veces por segundo.
    static LEIDOS: Mutex<Vec<(String, Vec<(String, String)>)>> = Mutex::new(Vec::new());
    let Ok(mut leidos) = LEIDOS.lock() else { return vec![] };
    if let Some(x) = leidos.iter().find(|x| x.0 == id) {
        return x.1.clone();
    }
    let Some(principal) = sfz(id) else { return vec![] };
    let archivos: Vec<PathBuf> = sfz_en(principal.parent().unwrap_or(Path::new("."))).into_iter().filter(|p| p.parent() == principal.parent()).collect();
    let mut incluidos = std::collections::HashSet::new();
    for a in &archivos {
        let t = std::fs::read(a).unwrap_or_default();
        for l in String::from_utf8_lossy(&t).lines() {
            if let Some(r) = l.trim_start().strip_prefix("#include") {
                incluidos.insert(r.split("//").next().unwrap_or("").trim().trim_matches('"').to_string());
            }
        }
    }
    let v: Vec<_> = archivos
        .iter()
        .filter_map(|a| Some((a.file_name()?.to_str()?.to_string(), a.file_stem()?.to_str()?.to_string())))
        .filter(|(a, _)| !incluidos.contains(a))
        .map(|(a, n)| {
            // «07-14x65maple» → «14x65maple»: el número es solo para ordenar.
            let corto = n.split_once('-').filter(|(x, r)| x.len() <= 2 && x.chars().all(|c| c.is_ascii_digit()) && !r.trim().is_empty()).map_or(n.as_str(), |x| x.1.trim());
            (a, corto.replace('_', " "))
        })
        .collect();
    leidos.push((id.to_string(), v.clone()));
    v
}

pub fn instalada(id: &str) -> bool {
    sfz(id).is_some()
}

/// Estado de una descarga en curso: el resultado cuando termina (el progreso se lee del tamaño del
/// archivo temporal, ver `temporal`).
#[derive(Default)]
pub struct Descarga {
    pub terminada: Option<Result<(), String>>,
}

/// Archivo temporal de la descarga (su tamaño da el progreso).
pub fn temporal(id: &str) -> PathBuf {
    datos().join("librerias").join(format!(".{id}.zip"))
}

/// Descarga y descomprime un paquete en otro hilo.
pub fn instalar(p: &'static Paquete) -> Arc<Mutex<Descarga>> {
    let estado = Arc::new(Mutex::new(Descarga::default()));
    let e = estado.clone();
    std::thread::spawn(move || {
        let r = (|| -> Result<(), String> {
            let zip = temporal(p.id);
            std::fs::create_dir_all(zip.parent().unwrap()).map_err(|e| e.to_string())?;
            let mut curl = std::process::Command::new("curl");
            curl.args(["-sfL", "--retry", "2", "-o"])
                .arg(&zip)
                .arg(p.url);
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                curl.creation_flags(0x0800_0000);
            }
            let st = curl
                .status()
                .map_err(|e| format!("no se pudo ejecutar curl: {e}"))?;
            if !st.success() {
                return Err("la descarga falló (revisa la conexión)".into());
            }
            let destino = carpeta(p.id);
            if p.url.ends_with(".7z") {
                sevenz_rust2::decompress_file(&zip, &destino)
                    .map_err(|e| format!("no se pudo descomprimir el 7z: {e}"))?;
            } else {
                let archivo = std::fs::File::open(&zip).map_err(|e| e.to_string())?;
                let mut z = zip::ZipArchive::new(archivo)
                    .map_err(|e| format!("el archivo descargado no es un zip válido: {e}"))?;
                z.extract(&destino)
                    .map_err(|e| format!("no se pudo descomprimir: {e}"))?;
            }
            let _ = std::fs::remove_file(&zip);
            // Un paquete de sonidos sueltos: se reparten en las teclas.
            if sfz_en(&destino).is_empty() && crate::sonidos_sueltos::armar(&destino).map_err(|e| format!("no se pudo preparar: {e}"))? == 0 {
                return Err("el paquete no trae sonidos que QUANTUM pueda usar".into());
            }
            Ok(())
        })();
        if let Ok(mut d) = e.lock() {
            d.terminada = Some(r);
        }
    });
    estado
}

pub fn tamano(bytes: u64) -> String {
    if bytes >= 1 << 30 {
        format!("{:.1} GB", bytes as f64 / (1u64 << 30) as f64)
    } else {
        format!("{} MB", bytes / (1 << 20))
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn principal_es_el_kit_completo() {
        let r = |v: &[&str]| principal(v.iter().map(PathBuf::from).collect()).unwrap();
        assert_eq!(r(&["k/Multi/Ambience left.sfz", "k/Multi/Hihat.sfz", "k/Stereo/Kit.sfz"]), Path::new("k/Stereo/Kit.sfz"));
        assert_eq!(r(&["01-pluck.sfz", "Stereo/otro.sfz"]), Path::new("01-pluck.sfz"));
    }

    /// Instalación completa con un paquete local: descarga (curl con file://), descompresión y .sfz.
    #[test]
    fn instalar_paquete_local() {
        use std::io::Write;
        let tmp = std::env::temp_dir().join(format!("quantum-librerias-{}", std::process::id()));
        std::fs::create_dir_all(&tmp).unwrap();
        // SAFETY: la prueba no lee otras variables de entorno en paralelo.
        unsafe { std::env::set_var("XDG_DATA_HOME", &tmp) };
        let zip_ruta = tmp.join("paquete.zip");
        let mut z = zip::ZipWriter::new(std::fs::File::create(&zip_ruta).unwrap());
        let op = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        z.add_directory("Piano Prueba/samples", op).unwrap();
        z.start_file("Piano Prueba/Piano.sfz", op).unwrap();
        z.write_all(b"<region> sample=samples/c4.wav pitch_keycenter=60")
            .unwrap();
        z.start_file("Piano Prueba/samples/c4.wav", op).unwrap();
        z.write_all(&[0u8; 64]).unwrap();
        z.finish().unwrap();
        let url: &'static str =
            Box::leak(format!("file://{}", zip_ruta.display()).into_boxed_str());
        let p: &'static Paquete = Box::leak(Box::new(Paquete {
            id: "prueba",
            nombre: "Prueba",
            autor: "",
            licencia: "CC0-1.0",
            credito: "",
            categoria: "Pianos",
            descripcion: "",
            url,
            bytes: 1,
        }));
        let d = instalar(p);
        let fin = (0..200).find_map(|_| {
            std::thread::sleep(std::time::Duration::from_millis(25));
            d.lock().unwrap().terminada.clone()
        });
        assert_eq!(fin, Some(Ok(())));
        let sfz = sfz("prueba").expect("tiene su .sfz");
        assert!(sfz.ends_with("Piano Prueba/Piano.sfz"), "{}", sfz.display());
        assert!(!temporal("prueba").exists(), "el zip temporal se borra");
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn ajuste_ida_y_vuelta() {
        let a = Ajuste { programa: "07-14x65maple.sfz".into(), controles: engine::Controles::from([(100, 5.0), (81, 12.5)]), volumen: Some(0.5) };
        let t = a.texto("frankensnare");
        assert_eq!(t, "frankensnare|p=07-14x65maple.sfz|81=12.5|100=5|v=0.5");
        assert_eq!(Ajuste::leer(&t), ("frankensnare", a));
        // Las canciones de antes traen solo el id; lo que no se entiende se ignora.
        assert_eq!(Ajuste::leer("cello"), ("cello", Ajuste::default()));
        assert_eq!(Ajuste::leer("cello|x=1|7=nan|raro").1, Ajuste::default());
    }

    #[test]
    fn catalogo_sin_repetidos_y_con_creditos() {
        let mut ids: Vec<_> = CATALOGO.iter().map(|p| p.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), CATALOGO.len());
        for p in &CATALOGO {
            assert!(p.url.starts_with("https://github.com/") || p.url.starts_with("https://freepats.zenvoid.org/"), "{}", p.id);
            // Las licencias con atribución llevan su crédito.
            assert_eq!(
                p.licencia.starts_with("CC-BY"),
                !p.credito.is_empty(),
                "{}",
                p.id
            );
        }
    }
}
