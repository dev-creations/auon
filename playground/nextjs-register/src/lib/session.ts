/**
 * Global session state of the example application.
 *
 * @state Session
 * @always route == "/dashboard" => user != null
 * @always user != null => lastError == null
 * @eventually submitting => within 5s !submitting
 */
export interface Session {
  route: "/register" | "/dashboard";
  user: string | null;
  lastError: string | null;
  submitting: boolean;
}
