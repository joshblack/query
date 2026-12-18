import { Button } from "@acme/ui";
import theme from "./Theme.module.css";

export function App() {
  return <Button className={theme.accent} style={{ backgroundColor: "red" }} />;
}
