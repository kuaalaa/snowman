import { memo } from 'react'

// Each contour follows the same two ridges, with a shifting saddle between them.
const contours = Array.from({ length: 42 }, (_, index) => {
  const depth = index / 41
  const left = 30 + depth * 235
  const right = 170 + depth * 140
  return [
    'M -20 ' + left,
    'C 220 ' + (left - 45) + ' 350 ' + (265 - depth * 65) + ' 620 ' + (196 + depth * 55),
    'S 975 ' + (right - 200) + ' 1220 ' + (right - 125 + depth * 110),
  ].join(' ')
})

export const Drift = memo(function Drift() {
  return <svg className="drift" aria-hidden="true" viewBox="0 0 1200 310" preserveAspectRatio="none" fill="none" stroke="currentColor">
    {contours.map((path, index) => <path key={index} d={path} vectorEffect="non-scaling-stroke" strokeWidth=".65" />)}
  </svg>
})
