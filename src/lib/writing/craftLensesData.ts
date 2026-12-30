export const EN_STARTER_WORDS: readonly string[] = [
  'just',
  'really',
  'very',
  'suddenly',
  'seemed to',
  'seems to',
  'began to',
  'started to',
  'actually',
  'literally',
];

export const ID_STARTER_WORDS: readonly string[] = [
  'tiba-tiba',
  'sebenarnya',
  'rupanya',
  'sepertinya',
  'tampaknya',
  'rasanya',
  'memang',
  'benar-benar',
  'entah mengapa',
  'tentu saja',
];

export const STOPWORDS = new Set<string>([
  'a', 'an', 'the', 'and', 'or', 'but', 'if', 'then', 'else', 'when', 'while', 'where', 'what', 'which', 'who', 'whom', 'whose', 'why', 'how',
  'in', 'on', 'at', 'to', 'for', 'of', 'from', 'by', 'with', 'about', 'against', 'between', 'into', 'through', 'during', 'before', 'after',
  'above', 'below', 'under', 'over', 'again', 'further', 'once', 'here', 'there', 'all', 'any', 'both', 'each', 'few', 'more', 'most',
  'other', 'some', 'such', 'no', 'nor', 'not', 'only', 'own', 'same', 'so', 'than', 'too', 'very', 'can', 'will', 'just', 'should', 'now',
  'is', 'am', 'are', 'was', 'were', 'be', 'been', 'being', 'have', 'has', 'had', 'having', 'do', 'does', 'did', 'doing', 'would', 'could',
  'might', 'must', 'shall', 'may', 'i', 'me', 'my', 'myself', 'we', 'our', 'ours', 'you', 'your', 'yours', 'he', 'him', 'his', 'himself',
  'she', 'her', 'hers', 'herself', 'it', 'its', 'itself', 'they', 'them', 'their', 'theirs', 'themselves', 'this', 'that', 'these', 'those',
  'as', 'until', 'because', 'out', 'up', 'down', 'off', 'back', 'still', 'also', 'even', 'like', 'one', 'two', 'said', 'says', 'asked',
  'yang', 'dan', 'di', 'ke', 'dari', 'pada', 'dalam', 'untuk', 'dengan', 'atau', 'ini', 'itu', 'tidak', 'tak', 'bukan', 'juga', 'sudah',
  'telah', 'belum', 'akan', 'sedang', 'bisa', 'dapat', 'harus', 'mau', 'ingin', 'ada', 'adalah', 'ialah', 'merupakan', 'oleh', 'karena',
  'sebab', 'sehingga', 'tetapi', 'tapi', 'namun', 'melainkan', 'padahal', 'sedangkan', 'jika', 'kalau', 'bila', 'apabila', 'ketika', 'saat',
  'waktu', 'sementara', 'sebelum', 'sesudah', 'setelah', 'sejak', 'hingga', 'sampai', 'agar', 'supaya', 'bahwa', 'seperti', 'bagai', 'antara',
  'tanpa', 'tentang', 'atas', 'bawah', 'depan', 'belakang', 'luar', 'sini', 'situ', 'sana', 'mana', 'siapa', 'apa', 'mengapa', 'kenapa',
  'bagaimana', 'berapa', 'kapan', 'aku', 'saya', 'kami', 'kita', 'kamu', 'engkau', 'kau', 'anda', 'kalian', 'dia', 'ia', 'beliau', 'mereka',
  'nya', 'pun', 'lah', 'kah', 'lagi', 'masih', 'baru', 'hanya', 'cuma', 'saja', 'sangat', 'amat', 'lebih', 'paling', 'terlalu',
  'semua', 'seluruh', 'setiap', 'tiap', 'para', 'banyak', 'sedikit', 'beberapa', 'satu', 'dua', 'tiga', 'lain', 'sendiri', 'sama',
  'kata', 'ujar', 'ucap', 'tanya', 'jawab', 'lalu', 'kemudian', 'maka', 'jadi', 'begitu', 'begini', 'demikian',
]);

export const STEM_EXCEPTIONS = new Set<string>([
  'masalah', 'sejarah', 'perintah', 'tingkah', 'merah', 'darah', 'salah', 'bawah', 'tengah', 'rumah',
  'lemah', 'mudah', 'indah', 'marah', 'parah', 'cerah', 'murah', 'susah', 'basah', 'kisah', 'pisah',
  'nikah', 'gajah', 'wajah', 'langkah', 'sungguh', 'tubuh', 'jatuh', 'penuh', 'butuh', 'utuh', 'luhur',
  'buku', 'kamu', 'suku', 'kuku', 'baku', 'laku', 'paku', 'daku', 'ilmu', 'tamu', 'jamu', 'temu',
  'this', 'that', 'glass', 'class', 'grass', 'press', 'dress', 'bless', 'chess', 'less', 'mess', 'pass',
  'need', 'seed', 'feed', 'reed', 'weed', 'bleed', 'breed', 'speed', 'greed', 'steed', 'freed',
  'king', 'ring', 'sing', 'wing', 'bring', 'thing', 'sting', 'swing', 'cling', 'fling', 'sling', 'string', 'spring',
]);
