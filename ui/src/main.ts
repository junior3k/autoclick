import { mount } from 'svelte';
import './css/tema.css';
import './css/app.css';
import './css/gravar.css';
import './css/rotinas.css';
import './css/automatico.css';
import './css/editor.css';
import './css/jogos.css';
import App from './App.svelte';

const app = mount(App, {
  target: document.getElementById('app')!,
});

export default app;
