import { account } from './remote_scopes';

/** Who is signed in, shared by the account button, Share and the scope menu.
 *  Undefined until asked, and on a site without accounts; null for nobody. */
class SignedIn {
  user: Awaited<ReturnType<typeof account>> = $state();
  refresh = async () => { this.user = await account(); };
}
export const signedIn = new SignedIn();
