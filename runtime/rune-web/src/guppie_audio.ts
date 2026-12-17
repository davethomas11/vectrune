import {
  configureAudioHost,
  pauseMusic,
  playMusic,
  playSound,
  registerMusic,
  registerSounds,
  resumeMusic,
  stopMusic,
} from './audio';
import type { MusicDefinition, SoundDefinition } from './types';

type AudioAssets = {
  sounds: Record<string, SoundDefinition>;
  music: Record<string, MusicDefinition>;
};

Object.assign(globalThis, {
  __RuneGuppieAudio: {
    install(assets: AudioAssets): void {
      configureAudioHost({ syncPage: false });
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
  },
});
