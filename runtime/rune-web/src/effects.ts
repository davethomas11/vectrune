// Browser effects kept behind a small adapter for headless logic execution.
export function downloadText(filename: string, content: string): void {
  if (typeof window === 'undefined' || typeof document === 'undefined') return;
  const blob = new Blob([content], { type: 'text/plain;charset=utf-8' });
  const url = URL.createObjectURL(blob);
  const a = document.createElement('a');
  a.href = url;
  a.download = filename;
  document.body.appendChild(a);
  a.click();
  document.body.removeChild(a);
  URL.revokeObjectURL(url);
}

export function copyText(text: string): void {
  if (typeof navigator !== 'undefined' && navigator.clipboard) {
    navigator.clipboard.writeText(text).catch(() => {});
    return;
  }
  // HTTP hosts such as 0.0.0.0 lack the Clipboard API. Copy during the button click.
  if (typeof document === 'undefined' || typeof document.execCommand !== 'function') return;
  const focused = document.activeElement;
  const input = document.createElement('textarea');
  input.value = text;
  input.readOnly = true;
  input.style.position = 'fixed';
  input.style.opacity = '0';
  document.body.appendChild(input);
  try {
    input.select();
    document.execCommand('copy');
  } finally {
    input.remove();
    if (focused instanceof HTMLElement) focused.focus();
  }
}
