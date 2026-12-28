output "runtime_service_account_email" {
  description = "Email of the least-privilege Cloud Run runtime service account."
  value       = google_service_account.runtime.email
}

output "deployer_service_account_email" {
  description = "Email of the keyless GitHub Actions deployer service account."
  value       = google_service_account.deployer.email
}

output "github_wif_provider_name" {
  description = "Resource name of the GitHub OIDC Workload Identity provider."
  value       = google_iam_workload_identity_pool_provider.github.name
}
