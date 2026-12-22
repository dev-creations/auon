// Non-invasive Yanluo contract overlay file for Huatong (F:\chinese-learning-app)
// Example overlay for real Next.js projects without modifying the target repository.

/**
 * Newsletter API effect (fetch boundary).
 *
 * @effect POST /api/newsletter
 * @param email valid email
 * @throws !valid(email)
 * @returns.async within 2s
 *   ok:            { status }
 *   invalid_email
 *   unavailable
 *   rate_limited
 *   failed
 *   network_error
 */

/**
 * Newsletter signup form (Huatong homepage).
 *
 * @ui.component NewsLetterForm
 * @ui.action submit -> POST /api/newsletter
 *   ok:            show text("«labels.successTitle»")
 *   invalid_email: show error
 *   unavailable:   show error
 *   rate_limited:  show error
 *   failed:        show error
 *   network_error: show error
 *   invalid:       show error, !POST /api/newsletter
 */

/**
 * Better-Auth email login effect (client proxy boundary).
 *
 * @effect authClient.signIn.email
 * @param email valid email
 * @param password length >= 8
 * @throws !valid(email)
 * @throws password.length < 8
 * @returns.async within 2s
 *   ok:    { user }
 *   error: { message }
 */

/**
 * Huatong login form (react-hook-form + zod + better-auth + next/navigation).
 *
 * @ui.component LoginForm
 * @ui.action submit -> authClient.signIn.email
 *   ok:                                          route "/[lang]/dashboard"
 *   error (with authClient.signUp.email=ok):     route "/[lang]/dashboard", call authClient.signUp.email
 *   error (with authClient.signUp.email=error):  show error, call authClient.signUp.email
 *   invalid:                                     !authClient.signIn.email
 */

/**
 * Liveness probe.
 *
 * @http GET /api/healthz within 500ms
 *   ok: status 200, body "ok"
 */

/**
 * Newsletter HTTP endpoint (validation case).
 *
 * @http POST /api/newsletter within 2s
 *   invalid_email: status 400, form { email: "", locale: "en" }, contains "invalid_email"
 */
export {};
