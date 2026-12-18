import { lazy } from 'react'
import dynamic from 'next/dynamic'
import { lazyRouteComponent } from '@tanstack/react-router'
import { withBoundary } from './boundary'

const T2 = lazy(() => import('./t2'))
const T3 = dynamic(() => import('./t3').then((m) => m.T3))
const T4 = lazyRouteComponent(() => import('./t4'), 'T4')
const T5 = withBoundary(() => import('./t5').then((m) => ({ default: m.T5 })))

export const T1 = () => (
  <>
    <T2 />
    <T3 />
    <T4 />
    <T5 />
  </>
)
