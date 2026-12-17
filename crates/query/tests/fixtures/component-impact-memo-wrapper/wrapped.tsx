import { memo } from "react";
import { Button } from "./button";

function Impl() {
  return <Button />;
}

export const Wrapped = memo(Impl);
