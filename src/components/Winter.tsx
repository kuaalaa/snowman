import { Logo } from './Icon'

export function Winter() {
  return <div className="winter" aria-hidden="true">
    <svg viewBox="0 0 240 82" fill="none" stroke="currentColor" strokeLinecap="round">
      <defs>
        <path id="fir" d="M0 0v32M-4 10l4-8 4 8M-7 18l7-10 7 10M-9 26l9-11 9 11M-11 32l11-10 11 10" />
      </defs>
      <g opacity=".52" strokeWidth="1.4">
        <use href="#fir" transform="translate(54 33) scale(.87)" />
        <use href="#fir" transform="translate(77 19) scale(1.38)" />
        <use href="#fir" transform="translate(168 30) scale(1.07)" />
        <use href="#fir" transform="translate(190 40) scale(.68)" />
        <path d="M9 63q24-8 54-1t34 3m45 0q21 0 37-4t51 2M42 71h12m8 2h5m106-4h10m-31 6h5" />
      </g>
      <path d="M92 26v-8m-4 4h8m56-15v10m-5-5h10m49 21v6m-3-3h6"/>
      <path strokeWidth="2.5" d="M31 43h.1M61 17h.1M146 39h.1M178 23h.1M110 10h.1M90 49h.1M218 52h.1"/>
    </svg>
    <Logo size={56} />
  </div>
}

export function Skeleton({ label }: { label: string }) {
  return <div role="status" aria-label={label} className="skeleton"><i /><i /><i /></div>
}
