import { Button } from "./button";
import {
  Cycle,
  Either,
  Fixed,
  Forward,
  Opaque,
  Override,
  ReadMember,
  Rest,
  Strip,
} from "./wrappers";

export const Direct = () => <Button variant={"danger"} />;
export const Danger = () => <Forward tone="danger" />;
export const Plain = () => <Forward tone="plain" />;
export const Omitted = () => <Forward />;
export const Dynamic = () => <Forward tone={location.hash} />;
export const MemberPage = () => <ReadMember tone="danger" />;
export const RestPage = () => <Rest variant="danger" />;
export const StrippedPage = () => <Strip variant="danger" />;
export const FixedPage = () => <Fixed variant="plain" />;
export const OverridePage = () => <Override variant="danger" />;
export const OpaquePage = () => <Opaque config={{}} />;
export const EitherPage = () => <Either primary="plain" secondary="danger" />;
export const CyclePage = () => <Cycle intent="danger" />;
