import { Link } from 'react-router-dom';
import { btnSecondary } from '../components/ui';

export function NotFound() {
  return (
    <section className="mx-auto mt-16 max-w-md text-center">
      <h1 className="text-3xl font-semibold tracking-tight">That page is not here</h1>
      <p className="mt-3 text-base text-muted">The address may be out of date.</p>
      <div className="mt-6">
        <Link to="/library" className={btnSecondary}>
          Go to the library
        </Link>
      </div>
    </section>
  );
}
