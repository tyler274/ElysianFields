output "repository_url" {
  description = "Full Artifact Registry Docker push URL."
  value       = "${var.region}-docker.pkg.dev/${var.project_id}/${google_artifact_registry_repository.game_gateway.repository_id}"
}

output "repository_name" {
  description = "Resource name of the Artifact Registry repository."
  value       = google_artifact_registry_repository.game_gateway.name
}
