import type { CustomTouchIcon, CustomTouchIconObject, TouchIcon, TouchIconName } from './types';

/** Built-in minimal stroke icons rendered inside compact translucent touch badges. */
const PATHS: Record<TouchIconName, string> = {
  fist: '<path d="M7 11V7a1.5 1.5 0 0 1 3 0v3M10 10V6a1.5 1.5 0 0 1 3 0v4M13 10V7a1.5 1.5 0 0 1 3 0v4M16 11V8.5a1.5 1.5 0 0 1 3 0V14a6 6 0 0 1-6 6h-2a5 5 0 0 1-5-5v-2.5A1.5 1.5 0 0 1 7.5 11H9"/>',
  smash: '<path d="M12 3l2.2 4.8L19.5 6l-2.6 4.7L21 14l-5.2.8L14 20l-3.5-3.8L5 17.5l2.2-4.8L3 9.5l5.2-.8L12 3z"/>',
  sword: '<path d="M18.5 3.5L20.5 5.5 10 16l-2.5.5.5-2.5L18.5 3.5zM6.5 14.5l3 3M5 19l2-2"/>',
  fire: '<circle cx="12" cy="12" r="5"/><path d="M12 3v3M12 18v3M3 12h3M18 12h3"/>',
  shield: '<path d="M12 3l7 3v5c0 4.5-3 8.2-7 10-4-1.8-7-5.5-7-10V6l7-3z"/>',
  bolt: '<path d="M13 2L5 13h6l-1 9 9-12h-6l0-8z"/>',
  star: '<path d="M12 3l2.7 5.5 6.1.9-4.4 4.3 1 6.1L12 17l-5.4 2.8 1-6.1-4.4-4.3 6.1-.9L12 3z"/>',
  jump: '<path d="M12 19V5M6 11l6-6 6 6"/>',
  dash: '<path d="M4 8h9M2 12h13M6 16h9M15 8l5 4-5 4"/>',
  use: '<circle cx="12" cy="12" r="7"/><circle cx="12" cy="12" r="2.2" fill="currentColor" stroke="none"/>',
  pause: '<path d="M9 6v12M15 6v12"/>',
  play: '<path d="M8 6l10 6-10 6V6z" fill="currentColor"/>',
  fullscreen: '<path d="M4 9V4h5M15 4h5v5M20 15v5h-5M9 20H4v-5"/>',
  weapon: '<path d="M4 7h12l-3-3M20 17H8l3 3M20 7h-2M4 17h2"/>',
  left: '<path d="M15 6l-6 6 6 6"/>',
  right: '<path d="M9 6l6 6-6 6"/>',
  up: '<path d="M6 15l6-6 6 6"/>',
  down: '<path d="M6 9l6 6 6-6"/>',
  cam_left: '<path d="M19 12a7 7 0 0 0-12-4.9L4 10M4 5v5h5"/>',
  cam_right: '<path d="M5 12a7 7 0 0 1 12-4.9L20 10M20 5v5h-5"/>',
  paw: '<circle cx="8" cy="9" r="1.6" fill="currentColor" stroke="none"/><circle cx="12" cy="7" r="1.6" fill="currentColor" stroke="none"/><circle cx="16" cy="9" r="1.6" fill="currentColor" stroke="none"/><path d="M8.5 15.5c0-2 1.6-3.5 3.5-3.5s3.5 1.5 3.5 3.5c0 1.4-1.2 2.5-3.5 2.5s-3.5-1.1-3.5-2.5z"/>',
  skip: '<path d="M5 6l8 6-8 6V6zM17 6v12"/>',
};

function escapeAttr(value: string): string {
  return value.replace(/&/g, '&amp;').replace(/"/g, '&quot;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
}

function renderCustom(spec: CustomTouchIconObject): string {
  if (spec.src) {
    const trimmed = spec.src.trim();
    const lower = trimmed.toLowerCase();
    if (lower.startsWith('javascript:') || lower.startsWith('vbscript:')) return '';
    return `<img class="control-icon-img" src="${escapeAttr(trimmed)}" alt="" aria-hidden="true" draggable="false">`;
  }
  const paths = spec.paths ? spec.paths : spec.path ? [spec.path] : [];
  if (!paths.length) return '';
  const viewBox = escapeAttr(spec.view_box || '0 0 24 24');
  const fill = spec.fill ? 'currentColor' : 'none';
  const stroke = spec.fill ? 'none' : 'currentColor';
  const strokeWidth = spec.stroke_width ?? 2;
  const body = paths.map(d => `<path d="${escapeAttr(d)}"/>`).join('');
  return `<svg class="control-icon" viewBox="${viewBox}" fill="${fill}" stroke="${stroke}" stroke-width="${strokeWidth}" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${body}</svg>`;
}

export function renderTouchIcon(icon: TouchIcon, customIcons?: Record<string, CustomTouchIcon>): string {
  if (typeof icon !== 'string') return renderCustom(icon);
  const custom = customIcons?.[icon];
  if (custom !== undefined) {
    return typeof custom === 'string' ? renderCustom({ path: custom }) : renderCustom(custom);
  }
  const body = PATHS[icon as TouchIconName];
  if (!body) return '';
  return `<svg class="control-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${body}</svg>`;
}
