export function beep() {
  const audio = new AudioContext();
  const tone = audio.createOscillator();
  const gain = audio.createGain();
  tone.frequency.value = 660;
  tone.type = "sine";
  gain.gain.value = 0.035;
  tone.connect(gain);
  gain.connect(audio.destination);
  tone.start();
  gain.gain.exponentialRampToValueAtTime(0.0001, audio.currentTime + 0.35);
  tone.stop(audio.currentTime + 0.4);
  window.setTimeout(() => void audio.close(), 500);
}
