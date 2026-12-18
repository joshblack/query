import { IssuesMenu as Menu } from './menu'
import { ActionMenu as OtherMenu } from '@fixture/other'
import * as Primer from '@primer/react'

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
