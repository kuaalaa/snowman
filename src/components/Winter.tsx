import { Logo } from './Icon'

export function Winter() {
  return <div className="winter" aria-hidden="true">
    <svg viewBox="0 0 240 82" fill="none" stroke="currentColor" strokeLinecap="round">
      <defs>
        <path id="fir" d="M0 0v32M-4 10l4-8 4 8M-7 18l7-10 7 10M-9 26l9-11 9 11M-11 32l11-10 11 10" />
      </defs>
      <g strokeWidth=".85" opacity=".38">
        <path d="M20 60 43 41 56 52 82 30 104 55m32 0 20-19 20 15 9-7 29 16" />
        <path d="m35 48 8-7 6 5-5-1-2 3-2-2Zm115-6 6-6 9 7-7-2-2 3-2-3Z" />
      </g>
      <path fill="currentColor" stroke="none" d="M55 11a9 9 0 1 0 11 12A10 10 0 0 1 55 11Z" />
      <g opacity=".72" strokeWidth="1.4">
        <use href="#fir" transform="translate(54 33) scale(.87)" />
        <use href="#fir" transform="translate(77 19) scale(1.38)" />
        <use href="#fir" transform="translate(168 30) scale(1.07)" />
        <use href="#fir" transform="translate(190 40) scale(.68)" />
        <path d="M9 63q24-8 54-1t34 3m45 0q21 0 37-4t51 2M42 71h12m8 2h5m106-4h10m-31 6h5" />
      </g>
      <path d="M92 26v-8m-4 4h8m56-15v10m-5-5h10m49 21v6m-3-3h6"/>
      <path strokeWidth="2.5" d="M31 43h.1M72 11h.1M146 39h.1M178 23h.1M110 10h.1M90 49h.1M218 52h.1"/>
    </svg>
    <Logo size={56} />
  </div>
}

export function Skeleton({ label }: { label: string }) {
  return <div role="status" aria-label={label} className="skeleton"><i /><i /><i /></div>
}
