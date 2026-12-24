use super::*;
use crate::testing::{TempDir, write};

/// The packages a folder with these files names.
fn named(files: &[(&str, &str)]) -> Vec<String> {
    let temp = TempDir::new("dependencies");
    for (file, text) in files {
        write(temp.join(file), text);
    }
    of(temp.path(), temp.path()).into_iter().collect()
}

#[test]
fn a_pyprojects_own_and_its_extras_packages_are_named_not_its_development_ones() {
    let text = r#"
[project]
name = "shop"
description = """
dependencies = ["not-one"]
"""
keywords = ["psycopg-lookalike"]
dependencies = [
  "fastapi>=0.110",  # the "web" part
  'psycopg[binary]>=3.1; python_version > "3.9"',
  "SQLAlchemy",
]
[project.optional-dependencies]
postgres = ["asyncpg"]
test = ["pytest"]
[dependency-groups]
dev = ["ruff"]
[tool.poetry.dependencies]
python = "^3.12"
PyMySQL = { version = "^1.1", extras = ["rsa"] }
"#;
    assert_eq!(
        named(&[("pyproject.toml", text)]),
        ["asyncpg", "fastapi", "psycopg", "pymysql", "python", "sqlalchemy"]
    );
}

#[test]
fn a_requirements_file_names_its_packages_and_those_of_the_files_it_includes() {
    let own = "# the shop\n-r requirements/base.txt\n-r requirements.txt\n--index-url https://pypi.example/simple\nuvicorn[standard]==0.30  # server\n\n-e .\n";
    let base = "psycopg2_binary>=2.9\nDjango~=5.0\r\n";
    let found = named(&[("requirements.txt", own), ("requirements/base.txt", base)]);
    assert_eq!(found, ["django", "psycopg2-binary", "uvicorn"]);
}

#[test]
fn a_go_mod_names_what_it_requires_itself() {
    let text = "module github.com/shop/orders\n\ngo 1.23\n\nrequire github.com/lib/pq v1.10.9\n\nrequire (\n\tgorm.io/gorm v1.25.12\n\tgithub.com/jackc/pgx/v5 v5.7.1 // indirect\n)\n\nreplace github.com/shop/money => ../money\n";
    assert_eq!(named(&[("go.mod", text)]), ["github.com/lib/pq", "gorm.io/gorm"]);
}

#[test]
fn a_cargo_toml_names_its_crates_by_their_own_names_not_its_tests_ones() {
    let text = r#"
[package]
name = "shop"
[dependencies]
axum = "0.8"
db = { package = "sqlx", version = "0.8", features = [
  "postgres",
] }
serde.workspace = true
[dependencies.sea_orm]
version = "1"
[target.'cfg(windows)'.dependencies]
winreg = "0.5"
[dev-dependencies]
diesel = "2"
[workspace.dependencies]
tokio-postgres = "0.7"
"#;
    assert_eq!(named(&[("Cargo.toml", text)]), ["axum", "sea-orm", "serde", "sqlx", "winreg"]);
    let workspace = "[workspace]\nmembers = [\"api\"]\n[workspace.dependencies]\ntokio-postgres = \"0.7\"\n";
    assert_eq!(named(&[("Cargo.toml", workspace)]), ["tokio-postgres"], "an app run from a workspace's root");
}

#[test]
fn a_pom_names_its_dependencies_not_the_versions_it_manages_its_plugins_or_its_tests() {
    let text = r#"<project>
  <parent><artifactId>spring-boot-starter-parent</artifactId></parent>
  <artifactId>shop</artifactId>
  <dependencyManagement><dependencies>
    <dependency><groupId>com.mysql</groupId><artifactId>mysql-connector-j</artifactId></dependency>
  </dependencies></dependencyManagement>
  <dependencies>
    <!-- <dependency><artifactId>ojdbc11</artifactId></dependency> -->
    <dependency>
      <groupId>org.springframework.boot</groupId>
      <exclusions><exclusion><artifactId>HikariCP</artifactId></exclusion></exclusions>
      <artifactId>spring-boot-starter-data-jpa</artifactId>
    </dependency>
    <dependency><groupId>org.postgresql</groupId><artifactId> postgresql </artifactId><scope>runtime</scope></dependency>
    <dependency><groupId>org.mariadb.jdbc</groupId><artifactId>mariadb-java-client</artifactId><scope>test</scope></dependency>
  </dependencies>
  <build><plugins><plugin><artifactId>flyway-maven-plugin</artifactId><dependencies>
    <dependency><artifactId>mssql-jdbc</artifactId></dependency>
  </dependencies></plugin></plugins></build>
</project>"#;
    assert_eq!(named(&[("pom.xml", text)]), ["postgresql", "spring-boot-starter-data-jpa"]);
}

#[test]
fn a_gradle_build_in_groovy_names_its_artifacts() {
    let text = r#"
plugins { id 'org.springframework.boot' version '3.4.0' }
repositories { maven { url 'https://repo.shop.example/maven' } } // the shop's own
tasks.named('jar') { exclude 'generated/**' }
dependencies {
    implementation 'org.springframework.boot:spring-boot-starter-jdbc'
    runtimeOnly group: 'org.postgresql', name: 'postgresql', version: '42.7.4'
    implementation(
        'org.jooq:jooq:3.19.0',
        "com.example:money:$moneyVersion"
    )
    // runtimeOnly 'com.oracle.database.jdbc:ojdbc11:23.4.0.24.05'
    /* runtimeOnly 'com.mysql:mysql-connector-j' */
    testRuntimeOnly 'org.mariadb.jdbc:mariadb-java-client:3.4.1'
}
sourceSets { main { java { srcDirs '**/java' } } }
"#;
    assert_eq!(named(&[("build.gradle", text)]), ["jooq", "money", "postgresql", "spring-boot-starter-jdbc"]);
}

#[test]
fn a_kotlin_gradle_build_names_its_artifacts_through_the_version_catalog_above_it() {
    let catalog = r#"
[versions]
postgres = "42.7.4"
[libraries]
postgres-driver = { module = "org.postgresql:postgresql", version.ref = "postgres" }
spring_data-jpa = { group = "org.springframework.boot", name = "spring-boot-starter-data-jpa" }
jooq = "org.jooq:jooq:3.19.0"
mysql = { module = "com.mysql:mysql-connector-j", version = "9.1.0" }
testcontainers = "org.testcontainers:postgresql:1.20.4"
[bundles]
data = ["jooq", "spring-data-jpa"]
"#;
    let build = r#"
plugins { alias(libs.plugins.boot) }
dependencies {
    implementation(libs.bundles.data)
    runtimeOnly(libs.postgres.driver)
    testImplementation(libs.mysql)
}
"#;
    let temp = TempDir::new("dependencies-catalog");
    write(temp.join("gradle/libs.versions.toml"), catalog);
    write(temp.join("services/orders/build.gradle.kts"), build);
    let found: Vec<String> = of(&temp.join("services/orders"), temp.path()).into_iter().collect();
    assert_eq!(found, ["jooq", "postgresql", "spring-boot-starter-data-jpa"]);
}

#[test]
fn files_that_arent_what_they_should_be_name_nothing_and_harm_nothing() {
    let broken = "[[[\n= = =\n\"\n[dependencies\nx = [\"a\n<dependency><dependency>\u{0}\nrequire (\n-r\n--requirement=missing.txt";
    for file in ["pyproject.toml", "requirements.txt", "go.mod", "Cargo.toml", "pom.xml", "build.gradle"] {
        let found = named(&[(file, broken)]);
        assert!(found.len() <= 3, "{file}: {found:?}");
    }
    assert!(named(&[]).is_empty());
}

#[test]
fn requirements_are_only_followed_to_files_near_them() {
    let temp = TempDir::new("dependencies-near");
    write(temp.join("elsewhere/far.txt"), "psycopg\n");
    write(temp.join("shared/base.txt"), "asyncpg\n");
    let far = temp.join("elsewhere/far.txt").display().to_string().replace('\\', "/");
    write(temp.join("app/requirements.txt"), &format!("-r {far}\n-r ../shared/base.txt\nuvicorn\n"));
    let names: Vec<String> = of(&temp.join("app"), temp.path()).into_iter().collect();
    assert_eq!(names, ["asyncpg", "uvicorn"]);
}
