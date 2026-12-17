import styles from "./Button.module.css";

export function Button({ className }: { className?: string }) {
  return <button className={`${styles.root} ${className ?? ""}`}>Save</button>;
}
