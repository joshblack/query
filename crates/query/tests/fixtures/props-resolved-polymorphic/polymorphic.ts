import type { ForwardRefExoticComponent } from 'react'

export interface ForwardRefComponent<E, OwnProps = {}>
  extends ForwardRefExoticComponent<OwnProps & { as?: E }> {
  <As = E>(props: OwnProps & { as: As }): null
}
