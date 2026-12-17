import styles from "./Review.module.css";

type Props = { className?: string };

function ReassignedClass({ className }: Props) {
  className = "";
  return <button className={`${styles.reviewRoot} ${className}`} />;
}

function ReassignedMember(props: Props) {
  props.className = "";
  return <button className={`${styles.reviewRoot} ${props.className}`} />;
}

export function ReviewToolbar() {
  return (
    <>
      <ReassignedClass className={styles.differentColor} />
      <ReassignedMember className={styles.differentColor} />
    </>
  );
}

export function SameElementColors() {
  return (
    <button
      className={`${styles.reviewRoot} ${styles.sameColor} ${styles.importantColor} ${styles.differentColor}`}
    />
  );
}

export function DiscardedSequence() {
  return (<div className={styles.discarded} />, <div className={styles.kept} />);
}

export function DiscardedEventHandler() {
  return (
    <button onClick={() => <span className={styles.discarded} />}>
      <span className={styles.kept} />
    </button>
  );
}

export function ScopedClass() {
  return <div className={`${styles.scoped} ${styles.otherTheme}`} />;
}
