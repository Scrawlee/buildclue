//! The compiled half of the Python package; `python/sitescout` is the other.

/// Other threads run during a call.
#[pyo3::pymodule]
mod _core {
    use pyo3::prelude::*;

    #[pyfunction]
    fn detect(py: Python<'_>, input: &str) -> String {
        py.detach(|| sitescout_json::detect(input.as_bytes()))
    }

    #[pyfunction]
    fn detect_all(py: Python<'_>, input: &str) -> String {
        py.detach(|| sitescout_json::detect_all(input.as_bytes()))
    }

    #[pyfunction]
    fn files_to_read(py: Python<'_>, input: &str) -> String {
        py.detach(|| sitescout_json::files_to_read(input.as_bytes()))
    }

    #[pyfunction]
    fn check(py: Python<'_>, input: &str) -> String {
        py.detach(|| sitescout_json::check(input.as_bytes()))
    }

    #[pyfunction]
    fn files_to_check(py: Python<'_>, input: &str) -> String {
        py.detach(|| sitescout_json::files_to_check(input.as_bytes()))
    }

    #[pyfunction]
    fn explain(py: Python<'_>, input: &str) -> String {
        py.detach(|| sitescout_json::explain(input.as_bytes()))
    }
    #[pyfunction]
    fn needs(py: Python<'_>, input: &str) -> String {
        py.detach(|| sitescout_json::needs(input.as_bytes()))
    }

    #[pyfunction]
    fn diagnose(py: Python<'_>, input: &str) -> String {
        py.detach(|| sitescout_json::diagnose(input.as_bytes()))
    }
}
