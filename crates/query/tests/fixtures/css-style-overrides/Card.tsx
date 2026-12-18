import type { CSSProperties } from "react";
import styles from "./Card.module.css";

type Props = { className?: string; style?: CSSProperties };

export function Card({ className, style }: Props) {
  return <div className={`${styles.root} ${className ?? ""}`} style={style} />;
}

export function InlineCard() {
  return (
    <div
      className={styles.root}
      style={{ color: "black", padding: 8, opacity: 1, margin: 0, color: "red" }}
    />
  );
}

export function Badge(props: Props) {
  return <span className={props.className} style={{ color: "purple" }} />;
}
