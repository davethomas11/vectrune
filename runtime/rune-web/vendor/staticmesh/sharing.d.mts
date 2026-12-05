type Description = { type: 'offer' | 'answer'; sdp: string };

export function createShareURL(base: string, session: string, description: Description): string;
export function parseShareURL(url: string): Description & { session: string };
