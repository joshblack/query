import { IssuesMenu as Menu } from './menu'
import Header from './header'
import { ActionMenu as OtherMenu } from '@fixture/other'
import * as Primer from '@primer/react'
import { SelectPanel } from '@primer/react/experimental'
import { ActionMenu as DeepMenu } from '@primer/react/lib/ActionMenu.js'
import { BarrelMenu } from './barrel'
import { IssuesMenu as StarMenu } from './stars'
import { Button as AmbiguousButton } from './ambiguous'

export const routeName = 'issues'

function Toolbar() {
  return <Menu />
}

export function IssuesIndex() {
  return (
    <>
      <Toolbar />
      <Menu />
    </>
  )
}

export function CycleStart() {
  return <CycleEnd />
}

function CycleEnd() {
  return <CycleStart />
}

export function Unrelated() {
  return <OtherMenu />
}

export function Direct() {
  return <Primer.ActionMenu />
}

export function Tied() {
  return (
    <>
      <Toolbar />
      <AnotherToolbar />
    </>
  )
}

function AnotherToolbar() {
  return <Menu />
}

export function WithHeader() {
  return <Header />
}

export function Experimental() {
  return <SelectPanel />
}

export function Deep() {
  return <DeepMenu />
}

export function ThroughBarrel() {
  return <BarrelMenu />
}

export function ThroughStars() {
  return <StarMenu />
}

export function Ambiguous() {
  return <AmbiguousButton />
}
