import { useEffect, useRef } from 'react';
import { initials } from './model';

export function Icon({ name, size = 20, ...props }) {
  const paths = {
    overview: <><rect x="3" y="3" width="7" height="7" rx="1.5"/><rect x="14" y="3" width="7" height="7" rx="1.5"/><rect x="3" y="14" width="7" height="7" rx="1.5"/><rect x="14" y="14" width="7" height="7" rx="1.5"/></>,
    contacts: <><path d="M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2m20 0v-2a4 4 0 0 0-3-3.87M16 3.13a4 4 0 0 1 0 7.75"/><circle cx="9" cy="7" r="4"/></>,
    pipeline: <><rect x="3" y="4" width="4" height="15" rx="1"/><rect x="10" y="4" width="4" height="10" rx="1"/><rect x="17" y="4" width="4" height="13" rx="1"/></>,
    activity: <path d="M3 12h4l3-8 4 16 3-8h4"/>,
    search: <><circle cx="10.5" cy="10.5" r="6.5"/><path d="m16 16 4 4"/></>,
    plus: <path d="M12 5v14M5 12h14"/>,
    arrow: <path d="M5 12h14m-5-5 5 5-5 5"/>,
    arrowUp: <path d="M6 18 18 6M6 6h12v12"/>,
    chevron: <path d="m9 5 7 7-7 7"/>,
    down: <path d="m6 9 6 6 6-6"/>,
    sort: <path d="m8 9 4-4 4 4m-8 6 4 4 4-4"/>,
    check: <path d="m5 12 4 4L19 6"/>,
    checkCircle: <><circle cx="12" cy="12" r="9"/><path d="m8 12 3 3 5-6"/></>,
    close: <path d="m6 6 12 12M6 18 18 6"/>,
    clock: <><circle cx="12" cy="12" r="9"/><path d="M12 7v5l3 2"/></>,
    trophy: <><path d="M8 3h8v6a4 4 0 0 1-8 0V3ZM8 5H4v2a4 4 0 0 0 4 4m8-6h4v2a4 4 0 0 1-4 4m-4 2v6m-4 2h8m-6-2h4"/></>,
    filter: <path d="M4 7h16M7 12h10m-7 5h4"/>,
    download: <path d="M12 3v12m-5-5 5 5 5-5M4 16v4h16v-4"/>,
    settings: <><path d="m9 3-1 3-3 1-2 5 2 5 3 1 1 3h6l1-3 3-1 2-5-2-5-3-1-1-3H9Z"/><circle cx="12" cy="12" r="3"/></>,
    help: <><circle cx="12" cy="12" r="9"/><path d="M9.5 9a2.5 2.5 0 0 1 5 0c0 2-2.5 2-2.5 4m0 3h.01"/></>,
    mail: <><rect x="3" y="5" width="18" height="14" rx="2"/><path d="m3 6 9 7 9-7"/></>,
    building: <><rect x="5" y="3" width="14" height="18" rx="1"/><path d="M9 7h1m4 0h1m-6 4h1m4 0h1m-4 10v-5h2v5"/></>,
    calendar: <><rect x="3" y="5" width="18" height="16" rx="2"/><path d="M7 3v4m10-4v4M3 11h18"/></>,
    note: <path d="M14 3H5v18h14V8l-5-5Zm0 0v5h5M8 12h8m-8 4h5"/>,
    edit: <path d="m15 4 5 5M4 20l5-1L21 7a2 2 0 0 0-5-5L4 14v6Z"/>,
    trash: <path d="M3 6h18M9 6V3h6v3m-9 0 1 15h10l1-15M10 10v7m4-7v7"/>,
    menu: <path d="M4 6h16M4 12h16M4 18h16"/>,
    spark: <path d="m12 3 2.5 6.5L21 12l-6.5 2.5L12 21l-2.5-6.5L3 12l6.5-2.5L12 3Z"/>,
  };
  return <svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.65" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true" {...props}>{paths[name] || paths.note}</svg>;
}
export function Logo() { return <div className="brand"><svg width="31" height="34" viewBox="0 0 31 34" fill="none" aria-hidden="true"><path d="M3 17C3 8 9 3 20 3v11C20 23 14 28 3 28V17Z" fill="#64784F"/><path d="M12 21C12 12 18 7 29 7v11c0 9-6 14-17 14V21Z" fill="#AFC198"/><path d="M12 21c0-5 2-9 8-12v5c0 7-3 11-8 13v-6Z" fill="#405437"/></svg><span>folio<span className="brand-period">.</span></span></div>; }
export function Avatar({ contact, size = '' }) { return <span className={`avatar ${contact.color || 'sage'} ${size}`}>{initials(contact.name)}</span>; }
export function StageBadge({ stage }) { return <span className={`stage-badge ${stage.toLowerCase()}`}><span/>{stage}</span>; }
export function Dialog({ title, onClose, children, drawer = false, className = '' }) {
  const ref = useRef(null), closeRef = useRef(onClose);
  closeRef.current = onClose;
  useEffect(() => {
    const previous = document.activeElement, bodyOverflow = document.body.style.overflow;
    document.body.style.overflow = 'hidden';
    const timer = setTimeout(() => (ref.current?.querySelector('[data-autofocus]') || ref.current?.querySelector('button, input, select, textarea'))?.focus(), 30);
    const onKey = event => {
      if (event.key === 'Escape') closeRef.current();
      if (event.key === 'Tab') {
        const nodes = [...ref.current.querySelectorAll('button:not(:disabled), a[href], input, select, textarea, [tabindex="0"]')].filter(el => el.offsetParent !== null);
        const first = nodes[0], last = nodes[nodes.length - 1];
        if (event.shiftKey && document.activeElement === first) { event.preventDefault(); last?.focus(); }
        if (!event.shiftKey && document.activeElement === last) { event.preventDefault(); first?.focus(); }
      }
    };
    document.addEventListener('keydown', onKey);
    return () => { clearTimeout(timer); document.body.style.overflow = bodyOverflow; document.removeEventListener('keydown', onKey); previous?.focus(); };
  }, []);
  return <div className={`dialog-overlay ${drawer ? 'drawer-overlay' : ''}`} onMouseDown={event => event.target === event.currentTarget && onClose()}><section ref={ref} role="dialog" aria-modal="true" aria-label={title} className={`${drawer ? 'drawer' : 'modal'} ${className}`}><div className="dialog-top"><span>{title}</span><button className="icon-button" onClick={onClose} aria-label="Close dialog"><Icon name="close"/></button></div>{children}</section></div>;
}
