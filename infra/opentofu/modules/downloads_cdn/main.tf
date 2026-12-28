# Stores Windows (x86_64), macOS (arm64/x86_64), Linux (x86_64), Android (.apk),
# and WASM web client bundles plus SHA-256 releases.json manifests.
resource "google_storage_bucket" "downloads" {
  project                     = var.project_id
  name                        = var.bucket_name
  location                    = var.location
  uniform_bucket_level_access = true
  force_destroy               = false
  public_access_prevention    = var.public_read ? "inherited" : "enforced"
  labels                      = var.labels

  versioning {
    enabled = true
  }

  cors {
    origin          = var.cors_origins
    method          = ["GET", "HEAD", "OPTIONS"]
    response_header = ["Content-Type", "Cache-Control", "ETag", "Cross-Origin-Resource-Policy"]
    max_age_seconds = 3600
  }

  lifecycle_rule {
    action {
      type = "Delete"
    }
    condition {
      num_newer_versions = 5
      with_state         = "ARCHIVED"
    }
  }

  lifecycle_rule {
    action {
      type = "AbortIncompleteMultipartUpload"
    }
    condition {
      age = 7
    }
  }
}

resource "google_storage_bucket_iam_member" "public_read" {
  count  = var.public_read ? 1 : 0
  bucket = google_storage_bucket.downloads.name
  role   = "roles/storage.objectViewer"
  member = "allUsers"
}

resource "google_compute_backend_bucket" "cdn" {
  count       = var.enable_cloud_cdn ? 1 : 0
  project     = var.project_id
  name        = "${var.bucket_name}-cdn-backend"
  bucket_name = google_storage_bucket.downloads.name
  enable_cdn  = true

  cdn_policy {
    cache_mode        = "CACHE_ALL_STATIC"
    default_ttl       = 3600
    max_ttl           = 86400
    negative_caching  = false
    serve_while_stale = 86400
  }
}
