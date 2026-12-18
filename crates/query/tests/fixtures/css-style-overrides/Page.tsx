import { Badge, Card } from "./Card";
import theme from "./Theme.module.css";

export function Page({ tone }: { tone: string }) {
  return (
    <>
      <Card style={{ color: tone, backgroundColor: "blue" }} />
      <Card style={{ color: "red", ...{ margin: 0 } }} />
      <Card style={{ color: null }} />
      <Badge className={theme.accent} />
    </>
  );
}
