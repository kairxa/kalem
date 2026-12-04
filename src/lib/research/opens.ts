const OPENS: readonly string[] = [
  'doc', 'docx', 'odt', 'rtf', 'txt', 'pages', 'fdx', 'fountain', 'xls', 'xlsx', 'ods', 'csv', 'tsv',
  'numbers', 'ppt', 'pptx', 'odp', 'key', 'epub', 'mobi', 'azw', 'azw3', 'fb2', 'djvu', 'heic', 'heif',
  'tif', 'tiff', 'bmp', 'avif', 'psd', 'mp3', 'm4a', 'wav', 'flac', 'ogg', 'oga', 'opus', 'aac', 'aif',
  'aiff', 'mp4', 'm4v', 'mov', 'webm', 'mkv', 'avi',
];

export function openable(name: string): boolean {
  const last = name.split('/').pop() ?? name;
  if (/[. ]$/.test(last)) return false;
  const ext = /\.([^.]+)$/.exec(last)?.[1] ?? '';
  return /^[\x20-\x7e]+$/.test(ext) && OPENS.includes(ext.replace(/[A-Z]/g, (c) => c.toLowerCase()));
}
