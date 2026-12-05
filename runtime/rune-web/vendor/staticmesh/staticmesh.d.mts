type Description = { type: 'offer' | 'answer'; sdp: string };

interface Room {
  readonly phase: string;
  on(event: 'connected' | 'disconnected' | 'reconnecting', listener: () => void): () => void;
  on(event: 'message' | 'error' | 'reconnect-failed', listener: (value: unknown) => void): () => void;
  createOffer(): Promise<Description>;
  createAnswer(offer: Description): Promise<Description>;
  acceptAnswer(answer: Description): Promise<void>;
  send(value: unknown): void;
  close(): void;
}

export function createRoom(options: { iceServers: RTCIceServer[] }): Room;

export function createHandshake(options: { serverUrl: string }): {
  createInvitation(room: Room, base: string, options: { signal: AbortSignal }): Promise<string>;
  joinInvitation(room: Room, invitation: string, options: { signal: AbortSignal }): Promise<void>;
  waitForAnswer(room: Room, invitation: string, options: { signal: AbortSignal }): Promise<void>;
};
