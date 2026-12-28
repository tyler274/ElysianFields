# Least-privilege runtime service account for Cloud Run services.
resource "google_service_account" "runtime" {
  project      = var.project_id
  account_id   = "ef-gateway-rt-${var.environment}"
  display_name = "Elysian Fields Gateway Runtime (${var.environment})"
}

# Read-only Secret Manager accessor scoped strictly to GEMINI_API_KEY secret
# when gemini_api backend mode is explicitly enabled (omitted in offline_fallback).
resource "google_secret_manager_secret_iam_member" "gemini_accessor" {
  count     = var.enable_gemini_secret_access && var.gemini_api_key_secret_id != "" ? 1 : 0
  project   = var.project_id
  secret_id = var.gemini_api_key_secret_id
  role      = "roles/secretmanager.secretAccessor"
  member    = "serviceAccount:${google_service_account.runtime.email}"
}

# Keyless GitHub Actions OIDC Workload Identity Federation (zero static JSON keys).
resource "google_iam_workload_identity_pool" "github" {
  project                   = var.project_id
  workload_identity_pool_id = "ef-github-oidc-${var.environment}"
  display_name              = "GitHub Actions OIDC (${var.environment})"
  description               = "Federated identity pool for release and OpenTofu deployments."
}

resource "google_iam_workload_identity_pool_provider" "github" {
  project                            = var.project_id
  workload_identity_pool_id          = google_iam_workload_identity_pool.github.workload_identity_pool_id
  workload_identity_pool_provider_id = "github-actions"
  display_name                       = "GitHub Actions Provider"

  attribute_mapping = {
    "google.subject"       = "assertion.sub"
    "attribute.repository" = "assertion.repository"
    "attribute.ref"        = "assertion.ref"
  }

  attribute_condition = (
    var.github_repository_id != ""
    ? "assertion.repository == '${var.github_repository}' && assertion.repository_id == '${var.github_repository_id}' && (assertion.ref == 'refs/heads/main' || assertion.ref.startsWith('refs/tags/v'))"
    : "assertion.repository == '${var.github_repository}' && (assertion.ref == 'refs/heads/main' || assertion.ref.startsWith('refs/tags/v'))"
  )

  oidc {
    issuer_uri = "https://token.actions.githubusercontent.com"
  }
}

resource "google_service_account" "deployer" {
  project      = var.project_id
  account_id   = "ef-gh-deploy-${var.environment}"
  display_name = "Elysian Fields GitHub Deployer (${var.environment})"
}

resource "google_service_account_iam_member" "deployer_wif_binding" {
  service_account_id = google_service_account.deployer.name
  role               = "roles/iam.workloadIdentityUser"
  member             = "principalSet://iam.googleapis.com/${google_iam_workload_identity_pool.github.name}/attribute.repository/${var.github_repository}"
}

# Explicit least-privilege deployer permissions (no Owner/Editor grants).
resource "google_project_iam_member" "deployer_run_developer" {
  project = var.project_id
  role    = "roles/run.developer"
  member  = "serviceAccount:${google_service_account.deployer.email}"
}

resource "google_service_account_iam_member" "deployer_act_as_runtime" {
  service_account_id = google_service_account.runtime.name
  role               = "roles/iam.serviceAccountUser"
  member             = "serviceAccount:${google_service_account.deployer.email}"
}

resource "google_artifact_registry_repository_iam_member" "deployer_ar_writer" {
  count      = var.artifact_repository_id != "" ? 1 : 0
  project    = var.project_id
  location   = var.region
  repository = var.artifact_repository_id
  role       = "roles/artifactregistry.writer"
  member     = "serviceAccount:${google_service_account.deployer.email}"
}

resource "google_storage_bucket_iam_member" "deployer_downloads_admin" {
  count  = var.downloads_bucket_name != "" ? 1 : 0
  bucket = var.downloads_bucket_name
  role   = "roles/storage.objectAdmin"
  member = "serviceAccount:${google_service_account.deployer.email}"
}
