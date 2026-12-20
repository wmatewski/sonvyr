import React, { useEffect, useState } from 'react'
import { createRoot } from 'react-dom/client'
import { ArrowDownToLine, ArrowUpRight, AudioLines, Disc3, Github, Headphones, Library, ListMusic, Menu, Monitor, Music2, Pause, Play, Repeat2, Search, Shuffle, SkipBack, SkipForward, SlidersHorizontal, Volume2, X } from 'lucide-react'
import './style.css'
import artwork from './sonvyr-art.png'

const repo = 'https://github.com/wmatewski/sonvyr'
const download = repo + '/releases/latest/download/Sonvyr-Setup.exe'

function Mark({ small = false }) {
  return <span className={'mark' + (small ? ' mark-small' : '')} aria-hidden="true">
    <svg viewBox="0 0 48 48" fill="none"><path d="M12 20v8M18 14v20M24 10v28M30 16v16M36 21v6" stroke="currentColor" strokeWidth="3.5" strokeLinecap="round"/></svg>
  </span>
}

function PlayerPreview() {
  return <div className="preview-wrap" aria-label="Ilustracja interfejsu Sonvyr">
    <div className="orbit orbit-one"/><div className="orbit orbit-two"/>
    <div className="app-window">
      <div className="window-title"><span className="window-dots"><i/><i/><i/></span><span>Sonvyr</span><span className="window-controls">— &nbsp; □ &nbsp; ×</span></div>
      <div className="app-body">
        <aside className="app-sidebar">
          <div className="app-brand"><Mark small/> <span>Sonvyr</span></div>
          <div className="app-nav active"><AudioLines/> <span>Start</span></div>
          <div className="app-nav"><Search/> <span>Szukaj</span></div>
          <div className="app-nav"><Library/> <span>Biblioteka</span></div>
          <div className="app-nav"><ListMusic/> <span>Kolejka</span></div>
          <div className="app-nav"><SlidersHorizontal/> <span>Ustawienia</span></div>
        </aside>
        <div className="app-content">
          <div className="app-heading">Dzień dobry <span>✦</span></div>
          <div className="album-feature">
            <img src={artwork} alt="" />
            <div className="album-label"><small>TERAZ ODTWARZANE</small><strong>Glass Horizons</strong><span>Sonvyr Sessions</span></div>
          </div>
          <div className="app-subhead">Ostatnio grane</div>
          {['Midnight Current', 'Afterglow'].map((name, i) => <div className="track" key={name}><span className={'track-art art-' + i}/><span><b>{name}</b><small>Sonvyr Sessions</small></span><em>{i ? '3:42' : '4:18'}</em></div>)}
        </div>
      </div>
      <div className="app-player">
        <div className="mini-track"><img src={artwork} alt=""/><span><b>Glass Horizons</b><small>Sonvyr Sessions</small></span></div>
        <div className="player-center"><div className="player-buttons"><Shuffle/><SkipBack/><span className="play-circle"><Pause fill="currentColor"/></span><SkipForward/><Repeat2/></div><div className="progress"><i/></div></div>
        <Volume2 className="volume"/>
      </div>
    </div>
  </div>
}

const features = [
  { icon: Headphones, title: 'Odtwarzanie pod kontrolą', text: 'Steruj muzyką, głośnością i kolejką. Wybieraj urządzenia Spotify Connect lub uruchom lokalny odtwarzacz.' },
  { icon: Library, title: 'Twoja biblioteka', text: 'Przeglądaj zapisane utwory, playlisty i historię. Wyszukuj albumy i artystów, a utwory dodawaj do playlist.' },
  { icon: Monitor, title: 'Natywny Windows', text: 'Lekka aplikacja desktopowa zbudowana w Rust i Iced. Dostosuj akcenty i układ list do swojego stylu.' },
]

function App() {
  const [release, setRelease] = useState(null)
  const [menu, setMenu] = useState(false)
  useEffect(() => {
    const controller = new AbortController()
    fetch('https://api.github.com/repos/wmatewski/sonvyr/releases/latest', { signal: controller.signal })
      .then(r => r.ok ? r.json() : null)
      .then(data => { if (data?.tag_name) setRelease(data.tag_name) })
      .catch(() => {})
    return () => controller.abort()
  }, [])
  const closeMenu = () => setMenu(false)
  return <>
    <header className="site-header">
      <div className="nav-shell">
        <a className="brand" href="#start" onClick={closeMenu}><Mark/> Sonvyr<span className="brand-dot">.</span></a>
        <button className="menu-toggle" onClick={() => setMenu(!menu)} aria-label={menu ? 'Zamknij menu' : 'Otwórz menu'} aria-expanded={menu}>{menu ? <X/> : <Menu/>}</button>
        <nav className={menu ? 'nav-links open' : 'nav-links'} aria-label="Nawigacja główna">
          <a href="#funkcje" onClick={closeMenu}>Funkcje</a>
          <a href="#instalacja" onClick={closeMenu}>Instalacja</a>
          <a className="github-link" href={repo} target="_blank" rel="noreferrer"><Github/> GitHub <ArrowUpRight/></a>
        </nav>
      </div>
    </header>
    <main>
      <section className="hero" id="start">
        <div className="hero-glow"/>
        <div className="hero-shell">
          <div className="hero-copy">
            <div className="eyebrow"><span className="status-dot"/> DESKTOPOWY ODTWARZACZ MUZYKI</div>
            <h1>Twoja muzyka.<br/><span>Twój rytm.</span></h1>
            <p>Odkryj Sonvyr — niezależny, natywny odtwarzacz dla Windows, który łączy Twoją bibliotekę Spotify z wygodnym sterowaniem muzyką.</p>
            <div className="hero-actions">
              <a className="primary-button" href={download}><ArrowDownToLine/> Pobierz na Windows</a>
              <a className="text-button" href="#funkcje">Poznaj funkcje <span>↘</span></a>
            </div>
            <div className="release-note"><span className="windows-icon">⊞</span> Windows <i/> {release ? `Wersja ${release}` : 'Najnowsze wydanie'} <i/> Open source</div>
          </div>
          <PlayerPreview/>
        </div>
      </section>
      <section className="features section-shell" id="funkcje">
        <div className="section-heading"><div><div className="section-kicker">MOŻLIWOŚCI</div><h2>Wszystko w jednym miejscu.</h2></div><p>Od odkrywania muzyki po ostatni utwór w kolejce.</p></div>
        <div className="feature-grid">{features.map(({ icon: Icon, title, text }) => <article className="feature" key={title}><div className="feature-icon"><Icon/></div><h3>{title}</h3><p>{text}</p></article>)}</div>
      </section>
      <section className="install section-shell" id="instalacja">
        <div className="install-panel"><div><div className="section-kicker">INSTALACJA</div><h2>Gotowy na swój rytm?</h2><p>Pobierz instalator, uruchom go i zaloguj się przez Spotify. Odtwarzanie wymaga konta Spotify Premium.</p></div><a className="primary-button" href={download}><ArrowDownToLine/> Pobierz instalator</a></div>
        <p className="install-hint">Instalator może wyświetlić ostrzeżenie Windows SmartScreen, ponieważ wydania są niepodpisane. <a href={repo + '/releases'}>Zobacz wydania <ArrowUpRight/></a></p>
      </section>
    </main>
    <footer><div className="footer-shell"><a className="brand" href="#start"><Mark small/> Sonvyr<span className="brand-dot">.</span></a><span>Projekt niezależny. Sonvyr nie jest powiązany ze Spotify.</span><a href={repo} target="_blank" rel="noreferrer">Kod źródłowy <ArrowUpRight/></a></div></footer>
  </>
}

createRoot(document.getElementById('root')).render(<App/>)
