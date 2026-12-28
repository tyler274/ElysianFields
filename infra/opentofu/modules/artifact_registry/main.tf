resource "google_artifact_registry_repository" "game_gateway" {
  project       = var.project_id
  location      = var.region
  repository_id = var.repository_id
  description   = "Container images for ef-ws-multiplayer-gateway and optional inference services."
  format        = "DOCKER"
  labels        = var.labels

  cleanup_policy_dry_run = false

  cleanup_policies {
    id     = "keep-recent-tagged"
    action = "KEEP"

    most_recent_versions {
      keep_count = 10
    }
  }

  cleanup_policies {
    id     = "delete-untagged-old"
    action = "DELETE"

    condition {
      tag_state  = "UNTAGGED"
      older_than = "604800s"
    }
  }
}
