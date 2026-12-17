import { Button } from "./Button";
import theme from "./Toolbar.module.css";

export function Toolbar() {
  return <Button className={theme["override"]} />;
}

export function PlainToolbar() {
  return (
    <div className={theme.override}>
      <Button />
    </div>
  );
}
