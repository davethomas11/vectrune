export function downloadRune(source: string, name: string): void {
  const url = URL.createObjectURL(new Blob([source], { type: 'text/plain;charset=utf-8' }));
  const link = document.createElement('a');
  link.href = url;
  link.download = `${name}.rune`;
  link.click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}
