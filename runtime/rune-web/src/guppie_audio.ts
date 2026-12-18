import {
  configureAudioHost,
  pauseMusic,
  playMusic,
  playSound,
  registerMusic,
  registerSounds,
  resumeMusic,
  stopMusic,
  unlockAudio,
} from './audio';
import type { MusicDefinition, SoundDefinition } from './types';

type AudioAssets = {
  sounds: Record<string, SoundDefinition>;
  music: Record<string, MusicDefinition>;
};

Object.assign(globalThis, {
  __RuneGuppieAudio: {
    install(assets: AudioAssets, deferPlayback = false): void {
      configureAudioHost({ syncPage: false, deferPlayback });
      registerSounds(assets.sounds);
      registerMusic(assets.music);
    },
    playSound(name: string): void {
      playSound(name);
    },
    playMusic(name: string): void {
      playMusic(name);
    },
    stopMusic,
    pauseMusic,
    resumeMusic,
    unlockAudio,
  },
});
